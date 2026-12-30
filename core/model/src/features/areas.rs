// SPDX-License-Identifier: MIT
//! New Bodies and New Components (mitcad#7513): each selected area of an
//! Extrude or a Revolve makes a body, or a component with its body, of its
//! own. Areas that touch stay apart, each with its own walls on the shared
//! border. What the two commands share: which area a profile or a picked
//! curve belongs to, the regions of each area, and the bodies and the tool
//! made of them. How one area becomes a solid is the command's own
//! (`extrude/area_tools.rs`, [`super::revolve`]).
//!
//! **What an area is.** A profile (a region with its holes, a whole text);
//! for a profile of curves or of body edges each region their closed loops
//! bound; for thin walls along sketch curves or body edges each run of
//! picked curves joined end to end. Every area is made by itself, as the
//! feature with that area alone would make it.
//!
//! **Which body is whose.** Each area has a number, which the document
//! gives when the feature is added or edited ([`AreaDef::number_areas`])
//! and keeps while the area stays selected: [`ProfileRef::area`] for a
//! profile, `areas` of the definition for picked curves and edges. The
//! body's id is made of that number ([`area_body`]), and a component of New
//! Components keeps it (`ComponentDef::created_for`), so neither depends on
//! the order of the profiles, on the other areas or on the order the kernel
//! gives solids in. The numbers of removed areas are not given again.
//!
//! **Pieces.** An area that becomes several solids (the letters of a text,
//! an area a sketch change left in two places) makes a body of each, all of
//! the one component. An area a line cuts in two is one area: its regions
//! fuse, as those of one reference do for every operation.
//!
//! **Changing the operation.** The numbers stay in the definition when the
//! operation is changed, and New Body and New Component then name each body
//! by the first of the areas in it ([`own_ids`]), so that a body keeps its
//! id where it stays the same body. A definition that never made a body of
//! each area has no numbers, and its bodies are numbered as they always
//! were.
//!
//! An area that cannot be made, or of which nothing is left, fails the
//! feature with that area painted. One that is gone from the sketch, or
//! has become a part of another selected area, is a warning, and the others
//! are made.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use super::curve_loop::{self, ProfileCurves};
use super::extrude::{
    EdgeProfile, Operation, ProfileEdges, ProfileRef, add_found_together, found_regions,
    narrow_profiles, no_profile, profile_sketch, without_pieces_within,
};
use super::{BodyChange, EvalContext, Extras, FeatureDef, FeatureOutput, SketchOutput};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::{Kernel, KernelError};
use crate::notice::{FeatureError, NoticePlace, said_around};
use crate::profile::{ProfileRegion, SketchFrame};
use crate::topo::{CurveId, EdgeName, FaceName, RoleKey, SegmentKey};

/// How many areas a feature can number: the body of area `a` has the index
/// `a`, its further pieces `a` plus this for each.
const AREA_LIMIT: u32 = 1 << 16;

/// The most pieces an area makes bodies of; the ids above are kept for
/// bodies that stand for missing ones ([`BodyUid::MISSING`]).
const PIECE_LIMIT: u32 = (1 << 16) - 2;

const TOO_MANY: &str = "too many areas have been numbered in this feature: use another feature \
                        for some of the profiles";

/// The words of an area that a sketch change made a part of another
/// selected one.
const PART_OF_ANOTHER: &str =
    "a selected area is part of another selected area now and makes no body of its own";

/// The words of an area of which the feature leaves nothing.
pub(super) const NOTHING_LEFT: &str = "nothing is left of the area";

/// The body the feature `feature` makes of piece `piece` (from 0) of its
/// area `area`.
pub fn area_body(feature: FeatureUid, area: u32, piece: u32) -> BodyUid {
    BodyUid::new(feature, area + piece * AREA_LIMIT)
}

/// The number of the area a New Bodies or New Components feature made
/// `body` of.
pub fn area_of(body: BodyUid) -> u32 {
    body.index % AREA_LIMIT
}

/// A picked sketch curve or body edge a feature follows instead of
/// profiles.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick<'a> {
    Curve {
        sketch: FeatureUid,
        curve: EntityUid,
    },
    Edge {
        body: BodyUid,
        edge: &'a EdgeName,
    },
}

impl<'a> Pick<'a> {
    /// The picks of a profile of curves, one entry after the other.
    pub(super) fn of_curves(entries: &'a [ProfileCurves]) -> Vec<Self> {
        entries
            .iter()
            .flat_map(|entry| {
                entry.curves.iter().map(|curve| Pick::Curve {
                    sketch: entry.sketch,
                    curve: *curve,
                })
            })
            .collect()
    }

    /// The picks of a profile of body edges.
    pub(super) fn of_edges(edges: &'a ProfileEdges) -> Vec<Self> {
        edges
            .edges
            .iter()
            .map(|edge| Pick::Edge {
                body: edges.body,
                edge,
            })
            .collect()
    }
}

/// Takes the curves `stays` says no to out of a profile of curves, asked
/// for each in its order.
pub(super) fn retain_curves(entries: &mut Vec<ProfileCurves>, stays: &mut dyn FnMut() -> bool) {
    for entry in entries.iter_mut() {
        entry.curves.retain(|_| stays());
        let (chain, curves) = (entry.chain, &entry.curves);
        entry
            .portions
            .retain(|p| chain || curves.contains(&p.curve));
    }
    entries.retain(|entry| !entry.curves.is_empty());
}

/// Refuses what has no areas of its own to make bodies of.
pub(super) fn check(surface: bool, body_face: bool) -> Result<(), String> {
    if surface {
        return Err("a surface is a new body or a new component, not one for each area".to_owned());
    }
    if body_face {
        return Err("a body face is one area: choose New Body or New Component".to_owned());
    }
    Ok(())
}

/// A definition whose operation can be one for each selected area: an
/// Extrude's or a Revolve's.
pub trait AreaDef {
    fn area_operation(&self) -> Operation;

    /// The regions of a sketch it takes; none for picks and a body face.
    fn area_profiles(&self) -> &[ProfileRef];

    fn area_profiles_mut(&mut self) -> &mut Vec<ProfileRef>;

    /// The picked curves or edges, in the order listed; none for profiles
    /// and a body face.
    fn picks(&self) -> Vec<Pick<'_>>;

    /// Takes the picks `stays` says no to out of the definition, asked for
    /// each in the order of [`AreaDef::picks`].
    fn retain_picks(&mut self, stays: &mut dyn FnMut() -> bool);

    /// The number of the area each pick belongs to, and the number the next
    /// new area gets when it is past the largest in use.
    fn area_store(&self) -> (&[u32], u32);

    fn area_store_mut(&mut self) -> (&mut Vec<u32>, &mut u32);

    /// Told of the curves (by name) and edges that went with removed areas.
    fn areas_removed(&mut self, _curves: &[String], _edges: &[EdgeName]) {}

    /// Whether every pick has its area's number.
    fn picks_are_numbered(&self) -> bool {
        self.picks().len() == self.area_store().0.len()
    }

    /// The names of the picks in the names of the faces and segments made
    /// from them: a curve by itself, one of another sketch than the first
    /// with its sketch, an edge by its place in the list.
    fn pick_names(&self) -> Vec<String> {
        let mut first = None;
        self.picks()
            .iter()
            .enumerate()
            .map(|(i, pick)| match pick {
                Pick::Curve { sketch, curve } => {
                    if first.get_or_insert(*sketch) == sketch {
                        curve.curve_name()
                    } else {
                        CurveId::SketchCurve {
                            sketch: *sketch,
                            curve: *curve,
                        }
                        .to_string()
                    }
                }
                Pick::Edge { .. } => format!("c{}", i + 1),
            })
            .collect()
    }

    /// The numbers of its areas, each once, in the order of the profiles or
    /// the picks.
    fn area_numbers(&self) -> Vec<u32> {
        let numbers: Vec<u32> = self
            .area_profiles()
            .iter()
            .filter_map(|p| p.area)
            .chain(self.area_store().0.iter().copied())
            .collect();
        distinct(&numbers)
    }

    /// The number the next new area gets.
    fn first_free(&self) -> u32 {
        self.area_numbers()
            .into_iter()
            .map(|n| n.saturating_add(1))
            .max()
            .unwrap_or(0)
            .max(self.area_store().1)
    }

    /// Gives every area its number: the one it is given, else the one the
    /// same profile or pick has in `old`, the definition before an edit,
    /// else a new one. Picks that are neither numbered nor known are one
    /// area (the document has numbered them by the chains and regions they
    /// make, `Document::with_area_numbers`). A feature of another operation
    /// is numbered only when it has been one of these before, so that an
    /// edit back finds the same bodies.
    fn number_areas(&mut self, old: Option<&dyn AreaDef>) -> Result<(), String> {
        let mut next = self.first_free().max(old.map_or(0, |old| old.first_free()));
        if !self.area_operation().per_area() && next == 0 {
            self.area_store_mut().0.clear();
            return Ok(());
        }
        let known = old.map_or(&[][..], |old| old.area_profiles());
        for profile in self
            .area_profiles_mut()
            .iter_mut()
            .filter(|p| p.area.is_none())
        {
            profile.area = known
                .iter()
                .find(|p| p.sketch == profile.sketch && p.region == profile.region)
                .and_then(|p| p.area);
            if profile.area.is_none() {
                profile.area = Some(next);
                next += 1;
            }
        }
        if !self.picks_are_numbered() {
            let before: Vec<(Pick<'_>, u32)> = match old {
                Some(old) if old.picks_are_numbered() => old
                    .picks()
                    .into_iter()
                    .zip(old.area_store().0.iter().copied())
                    .collect(),
                _ => Vec::new(),
            };
            let known: Vec<Option<u32>> = self
                .picks()
                .iter()
                .map(|pick| before.iter().find(|(p, _)| p == pick).map(|(_, n)| *n))
                .collect();
            let new = next;
            next += u32::from(known.iter().any(Option::is_none));
            *self.area_store_mut().0 = known.into_iter().map(|n| n.unwrap_or(new)).collect();
        }
        if next > AREA_LIMIT {
            return Err(TOO_MANY.to_owned());
        }
        self.keep_next(next);
        Ok(())
    }

    /// Remembers `next` as the next new area's number, where the numbers in
    /// use do not say it.
    fn keep_next(&mut self, next: u32) {
        *self.area_store_mut().1 = 0;
        if next > self.first_free() {
            *self.area_store_mut().1 = next;
        }
    }

    /// Takes the areas `keep` says no to out of the definition: their
    /// profiles or picks.
    fn keep_areas(&mut self, keep: &dyn Fn(u32) -> bool) {
        fn curves_of(profiles: &[ProfileRef]) -> Vec<String> {
            profiles
                .iter()
                .flat_map(|p| p.region.segments())
                .map(|s| s.curve.to_string())
                .collect()
        }
        let next = self.first_free();
        let before = curves_of(self.area_profiles());
        self.area_profiles_mut().retain(|p| p.area.is_none_or(keep));
        let left = curves_of(self.area_profiles());
        let mut curves: Vec<String> = before.into_iter().filter(|c| !left.contains(c)).collect();
        let mut edges: Vec<EdgeName> = Vec::new();
        if self.picks_are_numbered() {
            let kept: Vec<bool> = self.area_store().0.iter().map(|n| keep(*n)).collect();
            let names = self.pick_names();
            for ((pick, name), kept) in self.picks().into_iter().zip(names).zip(&kept) {
                match pick {
                    _ if *kept => {}
                    Pick::Curve { .. } => curves.push(name),
                    Pick::Edge { edge, .. } => edges.push(edge.clone()),
                }
            }
            let mut each = kept.iter().copied();
            self.retain_picks(&mut || each.next().unwrap_or(true));
            let mut each = kept.into_iter();
            self.area_store_mut()
                .0
                .retain(|_| each.next().unwrap_or(true));
        }
        self.areas_removed(&curves, &edges);
        self.keep_next(next);
    }
}

impl<P> FeatureDef<P> {
    /// The definition as one that can make a body or a component of each of
    /// its areas; None for the features that cannot.
    pub fn area_def(&self) -> Option<&dyn AreaDef> {
        match self {
            Self::Extrude(def) => Some(def),
            Self::Revolve(def) => Some(def),
            _ => None,
        }
    }

    pub(crate) fn area_def_mut(&mut self) -> Option<&mut dyn AreaDef> {
        match self {
            Self::Extrude(def) => Some(def),
            Self::Revolve(def) => Some(def),
            _ => None,
        }
    }
}

impl<P: Clone> FeatureDef<P> {
    /// The definition without its area `area`; None when it has no other,
    /// or no areas.
    pub(crate) fn without_area(&self, area: u32) -> Option<Self> {
        let mut def = self.clone();
        let areas = def.area_def_mut()?;
        areas.keep_areas(&|n| n != area);
        let left = !areas.area_numbers().is_empty();
        left.then_some(def)
    }

    /// The definition with its area `area` alone.
    pub(crate) fn only_area(&self, area: u32) -> Self {
        let mut def = self.clone();
        if let Some(areas) = def.area_def_mut() {
            areas.keep_areas(&|n| n == area);
        }
        def
    }
}

/// The numbers of the areas `def` makes a component of each for; None when
/// it does not.
pub(super) fn component_areas(def: &dyn AreaDef) -> Option<Vec<u32>> {
    (def.area_operation() == Operation::NewComponents).then(|| def.area_numbers())
}

/// The tool of one area.
pub(super) struct AreaTool<S> {
    pub area: u32,
    pub tool: S,
}

/// The regions of one area, and where they were picked.
pub(super) struct AreaRegions {
    pub area: u32,
    pub regions: Vec<ProfileRegion>,
    pub places: Vec<NoticePlace>,
}

/// Which area each of a list of picks belongs to, as numbers from 0 in the
/// order of the first pick of each.
pub(super) type Labels = Vec<u32>;

/// The tool of each area, and for picks without numbers the areas they make
/// ([`Labels`]).
pub(super) type AreaTools<S> = (Vec<AreaTool<S>>, Labels);

/// The bodies of the areas, each by its area's number, and their tools
/// together (apart, not fused) as the feature's tool: a pattern's or a
/// mirror's copy of it is a body of each area again.
pub(super) fn output<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    made: Vec<AreaTool<K::Shape>>,
    labels: Labels,
) -> Result<FeatureOutput<K::Shape>, String> {
    let mut output = FeatureOutput {
        extras: Extras {
            pick_areas: labels,
            ..Extras::default()
        },
        ..FeatureOutput::default()
    };
    for AreaTool { area, tool } in &made {
        let solids = ctx.kernel.solids(tool).map_err(|e| e.to_string())?;
        for (piece, solid) in (0..).zip(solids) {
            if piece >= PIECE_LIMIT {
                return Err(TOO_MANY.to_owned());
            }
            output
                .changes
                .push(BodyChange::Set(area_body(ctx.uid, *area, piece), solid));
        }
    }
    output.tool = Some(together(ctx.kernel, made)?);
    Ok(output)
}

/// What tells the faces made of one area: the segments of its profiles'
/// regions as the sketch has them now, or the names of its picks.
pub(crate) struct AreaMark {
    pub area: u32,
    segments: HashSet<SegmentKey>,
    curves: HashSet<String>,
}

impl AreaMark {
    /// The mark of the profile `profile` in its evaluated sketch.
    pub(crate) fn of_profile(profile: &ProfileRef, area: u32, sketch: &SketchOutput) -> Self {
        let regions = sketch
            .found(&profile.region)
            .map(|found| found.profiles(&profile.region))
            .unwrap_or_default();
        Self {
            area,
            segments: regions
                .iter()
                .flat_map(|r| &r.loops)
                .flat_map(|l| &l.segments)
                .map(|s| s.key.clone())
                .collect(),
            curves: HashSet::new(),
        }
    }

    /// The mark of the picks named `curves`.
    pub(crate) fn of_picks(area: u32, curves: HashSet<String>) -> Self {
        Self {
            area,
            segments: HashSet::new(),
            curves,
        }
    }

    /// Whether the feature `feature` made the face `face` along this area's
    /// boundary.
    fn made(&self, feature: FeatureUid, face: &FaceName) -> bool {
        face.feature == feature
            && matches!(&face.key, Some(RoleKey::Segment(segment))
                if self.segments.contains(segment)
                    || !self.curves.is_empty()
                        && self.curves.contains(&segment.curve.to_string()))
    }
}

/// The marks of the areas of a numbered definition, in the order of their
/// numbers.
fn marks(def: &dyn AreaDef, sketch: Option<&SketchOutput>) -> Vec<AreaMark> {
    let mut marks: BTreeMap<u32, AreaMark> = BTreeMap::new();
    let of_profiles = def.area_profiles().iter().filter_map(|p| {
        let area = p.area?;
        Some(AreaMark::of_profile(p, area, sketch?))
    });
    let of_picks = def
        .pick_names()
        .into_iter()
        .zip(def.area_store().0)
        .map(|(name, area)| AreaMark::of_picks(*area, HashSet::from([name])));
    for mark in of_profiles.chain(of_picks) {
        let known = marks
            .entry(mark.area)
            .or_insert_with(|| AreaMark::of_picks(mark.area, HashSet::new()));
        known.segments.extend(mark.segments);
        known.curves.extend(mark.curves);
    }
    marks.into_values().collect()
}

/// The names of the faces of `shape`; none where the kernel cannot list
/// them.
pub(crate) fn face_names<K: Kernel>(kernel: &K, shape: &K::Shape) -> Vec<FaceName> {
    let names = kernel.face_name_lists(shape).or_else(|_| {
        kernel
            .faces(shape)
            .map(|faces| faces.into_iter().map(|face| face.names).collect())
    });
    names
        .unwrap_or_default()
        .iter()
        .flatten()
        .filter_map(|name| name.parse().ok())
        .collect()
}

/// The first of the areas `marks` with a face that `feature` made of it
/// among `faces`: that area is in the body with these faces.
pub(crate) fn area_among(
    marks: &[AreaMark],
    feature: FeatureUid,
    faces: &[FaceName],
) -> Option<u32> {
    marks
        .iter()
        .find(|mark| faces.iter().any(|face| mark.made(feature, face)))
        .map(|mark| mark.area)
}

/// The result `output` of a New Body or New Component of a definition whose
/// areas have numbers, its bodies named by the first area in each: the body
/// New Bodies or New Components made of that area has the same id. As it is
/// for a definition without numbers and where a body tells no area.
pub(super) fn own_ids<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    def: &dyn AreaDef,
    mut output: FeatureOutput<K::Shape>,
) -> FeatureOutput<K::Shape> {
    let operation = def.area_operation();
    if operation.per_area() || !operation.makes_bodies() || def.first_free() == 0 {
        return output;
    }
    // (The regions found in it are what the evaluation read of it.)
    let reads = ctx.reads.len();
    let sketch = def
        .area_profiles()
        .first()
        .and_then(|p| profile_sketch(ctx, p).ok());
    ctx.reads.truncate(reads);
    let marks = marks(def, sketch.as_deref());
    let mut pieces: BTreeMap<u32, u32> = BTreeMap::new();
    let mut ids = Vec::with_capacity(output.changes.len());
    for change in &output.changes {
        let BodyChange::Set(_, solid) = change else {
            return output;
        };
        let faces = face_names(ctx.kernel, solid);
        let Some(area) = area_among(&marks, ctx.uid, &faces) else {
            return output;
        };
        let piece = pieces.entry(area).or_default();
        ids.push(area_body(ctx.uid, area, *piece));
        *piece += 1;
    }
    for (change, own) in output.changes.iter_mut().zip(ids) {
        if let BodyChange::Set(id, _) = change {
            *id = own;
        }
    }
    output
}

/// The tools as one shape, none fused with another.
pub(super) fn together<K: Kernel>(
    kernel: &K,
    made: Vec<AreaTool<K::Shape>>,
) -> Result<K::Shape, String> {
    let mut tools: Vec<K::Shape> = made.into_iter().map(|t| t.tool).collect();
    if tools.len() == 1 {
        return Ok(tools.remove(0));
    }
    kernel.compound(&tools).map_err(|e| e.to_string())
}

/// Builds the areas one by one with `build`; the first that cannot be made,
/// or leaves nothing, fails with its place.
pub(super) fn make_each<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    areas: Vec<AreaRegions>,
    mut build: impl FnMut(&mut EvalContext<'_, K>, &[ProfileRegion]) -> Result<K::Shape, String>,
) -> Result<Vec<AreaTool<K::Shape>>, String> {
    let several = areas.len() > 1;
    let mut made = Vec::with_capacity(areas.len());
    for area in areas {
        let tool = build(ctx, &area.regions);
        made.push(checked(ctx, area.area, tool, several, || area.places)?);
    }
    Ok(made)
}

/// The tool of the area `area`, refused where it was picked when it could
/// not be made or holds no solid to make a body of.
pub(super) fn checked<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    area: u32,
    tool: Result<K::Shape, String>,
    several: bool,
    places: impl FnOnce() -> Vec<NoticePlace>,
) -> Result<AreaTool<K::Shape>, String> {
    let solid = tool.and_then(|tool| {
        let solids = ctx.kernel.solids(&tool).map_err(|e| e.to_string())?;
        if solids.is_empty() {
            Err(NOTHING_LEFT.to_owned())
        } else {
            Ok(tool)
        }
    });
    match solid {
        Ok(tool) => Ok(AreaTool { area, tool }),
        Err(message) => Err(failed(&message, places(), several)),
    }
}

/// The failure `inner` of one of several areas about the places it was
/// picked at. (A cancel or a lack of memory is no area's.)
fn failed(inner: &str, places: Vec<NoticePlace>, several: bool) -> String {
    if KernelError::is_out_of_memory(inner) || inner.contains("canceled") {
        return inner.to_owned();
    }
    let text = if several {
        said_around(
            |message| format!("one of the selected areas cannot be made: {message}"),
            "one of the selected areas cannot be made: ",
            inner,
        )
    } else {
        inner.to_owned()
    };
    places
        .into_iter()
        .fold(FeatureError::from_text(&text), FeatureError::at)
        .text()
}

/// An area's `regions` offset in their sketch plane (mitcad#3211) by
/// `offset`, by themselves: two touching areas offset outward overlap,
/// inward they come apart.
pub(super) fn offset_regions<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    frame: &SketchFrame,
    regions: &[ProfileRegion],
    offset: &super::profile_offset::ProfileOffset,
) -> Result<Vec<ProfileRegion>, String> {
    let regions =
        super::profile_offset::offset_profiles(ctx, frame, regions.to_vec(), Some(offset))?;
    if regions.is_empty() {
        return Err(NOTHING_LEFT.to_owned());
    }
    Ok(regions)
}

/// The numbers of the picks, and no labels; or for picks without numbers
/// the labels `find` gives them, as both.
pub(super) fn numbers_or(def: &dyn AreaDef, find: impl FnOnce() -> Labels) -> (Vec<u32>, Labels) {
    if def.picks_are_numbered() {
        (def.area_store().0.to_vec(), Vec::new())
    } else {
        let labels = find();
        (labels.clone(), labels)
    }
}

/// The areas the loops of a profile of curves bound (mitcad#3212), in
/// their first sketch's frame.
pub(super) fn curve_areas<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    def: &dyn AreaDef,
    curves: &[ProfileCurves],
) -> Result<(Arc<SketchOutput>, Vec<AreaRegions>, Labels), String> {
    let (sketch, regions) = curve_loop::profile_regions(ctx, curves)?;
    let names = def.pick_names();
    let frame = sketch.frame;
    // A curve alone is no place of a sketch: the area it bounds is.
    let places: Vec<NoticePlace> = names
        .iter()
        .map(|name| {
            regions
                .iter()
                .find(|r| segment_names(r).any(|segment| segment == *name))
                .map_or_else(
                    || NoticePlace::point(frame.origin),
                    |on| {
                        let (low, high) = on.bounds();
                        let corners = [low, high, [low[0], high[1]], [high[0], low[1]]];
                        box_of(corners.map(|at| frame.point(at)))
                    },
                )
        })
        .collect();
    let (areas, labels) = pick_regions(ctx, def, &names, regions, &places)?;
    Ok((sketch, areas, labels))
}

/// The areas the loops of a profile of body edges bound (mitcad#5020), in
/// their plane; open or non-planar edges refused with `surface_only`.
pub(super) fn edge_areas<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    def: &dyn AreaDef,
    edges: &ProfileEdges,
    body: &K::Shape,
    surface_only: &str,
) -> Result<(SketchFrame, Vec<AreaRegions>, Labels), String> {
    let profile = EdgeProfile::read(ctx, edges, body)?;
    let (frame, regions) = profile.regions(surface_only)?;
    let places: Vec<NoticePlace> = edges
        .edges
        .iter()
        .map(|edge| NoticePlace::edge(edge.to_string()).in_body(&edges.body.to_string()))
        .collect();
    let (areas, labels) = pick_regions(ctx, def, &def.pick_names(), regions, &places)?;
    Ok((frame, areas, labels))
}

/// The regions that picked curves or edges bound (their segments named
/// `names`, by pick; picked at `places`), each with the area of the first
/// pick of its outer loop. A pick's area none of whose regions is left
/// warns.
fn pick_regions<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    def: &dyn AreaDef,
    names: &[String],
    regions: Vec<ProfileRegion>,
    places: &[NoticePlace],
) -> Result<(Vec<AreaRegions>, Labels), String> {
    // The first pick of a region: on its outer loop, else (every curve of
    // that loop added by Chain) on a hole's.
    let first_pick = |region: &ProfileRegion| -> usize {
        region
            .loops
            .iter()
            .find_map(|l| {
                names
                    .iter()
                    .position(|name| l.segments.iter().any(|s| s.key.curve.to_string() == *name))
            })
            .unwrap_or(0)
    };
    let mut regions: Vec<(usize, ProfileRegion)> =
        regions.into_iter().map(|r| (first_pick(&r), r)).collect();
    regions.sort_by_key(|(first, _)| *first);
    let (numbers, labels) = numbers_or(def, || {
        names
            .iter()
            .map(|name| {
                let on = regions
                    .iter()
                    .position(|(_, r)| segment_names(r).any(|segment| segment == *name));
                u32::try_from(on.unwrap_or(0)).unwrap_or(u32::MAX)
            })
            .collect()
    });
    let mut areas: Vec<AreaRegions> = Vec::new();
    for area in distinct(&numbers) {
        let own: Vec<ProfileRegion> = regions
            .iter()
            .filter(|(first, _)| numbers.get(*first) == Some(&area))
            .map(|(_, r)| r.clone())
            .collect();
        let places: Vec<NoticePlace> = numbers
            .iter()
            .zip(places)
            .filter(|(n, _)| **n == area)
            .map(|(_, place)| place.clone())
            .collect();
        if own.is_empty() {
            ctx.warn_at(PART_OF_ANOTHER.to_owned(), places);
        } else {
            areas.push(AreaRegions {
                area,
                regions: own,
                places,
            });
        }
    }
    if areas.is_empty() {
        return Err("the selected curves bound no area".to_owned());
    }
    Ok((areas, labels))
}

/// The regions each profile finds in the sketch now, by its area. A region
/// belongs to one area: to the one that names it as it is, else to the
/// first that finds it; a region that profiles picked together find only
/// together (mitcad#5891) goes to one that found none for itself. A profile
/// that is gone, or whose region is another area's now, warns and makes
/// nothing; when all are gone the feature fails as for every operation.
pub(super) fn profile_areas<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    def: &dyn AreaDef,
) -> Result<(Arc<SketchOutput>, Vec<AreaRegions>), String> {
    let profiles = def.area_profiles();
    let first = profiles.first().ok_or("no profiles selected")?;
    let (reads, warnings) = (ctx.reads.len(), ctx.warnings.len());
    let sketch = profile_sketch(ctx, first)?;
    let name = ctx.feature_name(first.sketch);
    let place = |p: &ProfileRef| NoticePlace::region_of(p.sketch, p.region.to_string());
    // As the profiles are listed.
    let mut areas: Vec<AreaRegions> = Vec::new();
    for p in profiles {
        let area = p.area.unwrap_or(0);
        match areas.iter_mut().find(|a| a.area == area) {
            Some(known) => known.places.push(place(p)),
            None => areas.push(AreaRegions {
                area,
                regions: Vec::new(),
                places: vec![place(p)],
            }),
        }
    }
    let mut missing: Option<&ProfileRef> = None;
    let mut taken: Vec<ProfileRegion> = Vec::new();
    // Exactly found first, so that a profile found by its likeness takes no
    // other's region.
    let exact: Vec<bool> = profiles
        .iter()
        .map(|p| sketch.found(&p.region).is_some_and(|f| f.exact))
        .collect();
    for wanted in [true, false] {
        for (p, _) in profiles.iter().zip(&exact).filter(|(_, e)| **e == wanted) {
            let Some(found) = sketch.found(&p.region) else {
                missing.get_or_insert(p);
                ctx.warn_at(no_profile(&name, &p.region), vec![place(p)]);
                continue;
            };
            if let Some(warning) = found.warning(&p.region, &name) {
                ctx.warn_at(warning, vec![place(p)]);
            }
            let number = p.area.unwrap_or(0);
            for region in found.profiles(&p.region) {
                if !taken.iter().any(|r| r.loops == region.loops) {
                    taken.push(region.clone());
                    if let Some(area) = areas.iter_mut().find(|a| a.area == number) {
                        area.regions.push(region);
                    }
                }
            }
        }
    }
    // A stored piece of a face sketch's area inside another selected area is
    // that one's (mitcad#4410).
    let mut whole = taken;
    without_pieces_within(&sketch, &mut whole);
    for area in &mut areas {
        area.regions
            .retain(|r| whole.iter().any(|w| w.loops == r.loops));
    }
    if exact.contains(&false) {
        let mut found = whole.clone();
        add_found_together(&sketch, profiles, &mut found);
        for region in found.split_off(whole.len()) {
            let at = areas.iter().position(|a| a.regions.is_empty()).unwrap_or(0);
            areas[at].regions.push(region);
        }
    }
    if areas.iter().all(|a| a.regions.is_empty())
        && let Some(p) = missing
    {
        return Err(no_profile(&name, &p.region));
    }
    for area in areas.iter().filter(|a| a.regions.is_empty()) {
        // (One that is gone has said so.)
        let gone = profiles
            .iter()
            .filter(|p| p.area.unwrap_or(0) == area.area)
            .all(|p| sketch.found(&p.region).is_none());
        if !gone {
            ctx.warn_at(PART_OF_ANOTHER.to_owned(), area.places.clone());
        }
    }
    areas.retain(|a| !a.regions.is_empty());
    if ctx.warnings.len() == warnings {
        let regions: Vec<ProfileRegion> = found_regions(&sketch, profiles, &name)
            .map(|(regions, _)| regions)
            .unwrap_or_default();
        narrow_profiles(ctx, reads, profiles, &sketch, &regions);
    }
    Ok((sketch, areas))
}

/// The names of the curves a region's segments run along.
pub(super) fn segment_names(region: &ProfileRegion) -> impl Iterator<Item = String> + '_ {
    region
        .loops
        .iter()
        .flat_map(|l| &l.segments)
        .map(|s| s.key.curve.to_string())
}

/// The numbers, each once, in their order.
pub(super) fn distinct(numbers: &[u32]) -> Vec<u32> {
    let mut seen = BTreeSet::new();
    numbers
        .iter()
        .copied()
        .filter(|number| seen.insert(*number))
        .collect()
}

/// The box around the points, as a place.
pub(super) fn box_of(points: impl IntoIterator<Item = [f64; 3]>) -> NoticePlace {
    let mut bounds: Option<([f64; 3], [f64; 3])> = None;
    for p in points {
        let (min, max) = bounds.get_or_insert((p, p));
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    let (min, max) = bounds.unwrap_or(([0.0; 3], [0.0; 3]));
    NoticePlace::Box { min, max }
}
