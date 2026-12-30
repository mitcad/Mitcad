// SPDX-License-Identifier: MIT
//! Combine: a target body joined with, cut by or intersected
//! with tool bodies. The target keeps its id and the faces of all bodies
//! keep their names through the boolean. Join gives one body per
//! disconnected piece of the union (mitcad#2986: bodies that do not touch
//! stay separate bodies), the piece holding the target keeping its id and
//! the others becoming bodies of the combine as a cut's pieces do (with
//! `one_body`, as the importers write a file's join, the union stays one
//! body). A join that leaves tool bodies apart says which (mitcad#5701): a
//! remark per kind with their pieces' boxes, the tools that touch the
//! target only along an edge, a line or at a point told from those that do
//! not touch it. Cut may
//! split the target, the first
//! piece in geometric order keeping its id and the others becoming bodies
//! of the combine (ids kept after upstream edits, `pieces.rs`); Intersect keeps the common volume as one body (the tools
//! count as their union, experiment K48), and one that has none because a
//! surface body took a solid's place names it (mitcad#7493). The tools are consumed unless
//! kept. With `new_component` the result (the target) goes into a new
//! component (F6).
//!
//! Tools may be bodies of another component (mitcad#104), each read where
//! an occurrence shows it ([`OccurrenceLink`], `links.rs`): a tool entry
//! `{"body": "F2.b0", "occurrence": "O1"}` (mitcad#544; the same body once
//! per occurrence, two screws of one part as two tools), or, as files of
//! earlier versions have them, a plain id with its link in `tool_links`.
//! The tool is read in its component and moved into the combine's
//! coordinates by the placements at the combine's point of the timeline;
//! a consumed tool leaves its own component.
//!
//! A cut may take a clearance (mitcad#2928): copies of the tools grown by
//! it on every side ([`Kernel::offset_solid`]) cut in their place, so the
//! cavity leaves that gap around each tool; the tools themselves are not
//! changed.
//!
//! A cut may take its targets from a cut scope instead of one target body
//! (mitcad#3176): the components of an assembly the tools reach, or the
//! Target Bodies picked one by one, each where it was picked (mitcad#3230:
//! one cutter through sheet metal and other solids at once). Each target
//! is cut where it is, a sheet's walls as `sheet_walls` chooses.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::marker::PhantomData;

use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

use super::extras::Extras;
use super::joint::OccurrencePath;
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::ids::BodyUid;
use crate::kernel::{BooleanOp, Kernel};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::transform::Transform;

/// The combine operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombineOperation {
    Join,
    Cut,
    Intersect,
}

/// A tool body: written as its id (`"F4.b0"`, a body of the combine's own
/// component, or one `tool_links` links), or as a body where an occurrence
/// shows it (`{"body": "F2.b0", "occurrence": "O1", "context": "O2"}`,
/// mitcad#544): `occurrence` the path to the tool's component (an
/// [`OccurrenceLink`]'s `source`), `context` the one to the combine's (its
/// `target`; default the first path).
#[derive(Debug, Clone, PartialEq)]
pub struct CombineTool {
    pub body: BodyUid,
    /// Where the tool is seen; none for a plain id.
    pub link: Option<OccurrenceLink>,
}

impl CombineTool {
    /// A body of the combine's own component (or one `tool_links` links).
    pub fn own(body: BodyUid) -> Self {
        Self { body, link: None }
    }

    /// A body where an occurrence shows it.
    pub fn linked(body: BodyUid, link: OccurrenceLink) -> Self {
        Self {
            body,
            link: Some(link),
        }
    }
}

impl fmt::Display for CombineTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.link {
            Some(link) if !link.source.is_empty() => write!(f, "{} in {}", self.body, link.source),
            Some(_) => write!(f, "{} in the root", self.body),
            None => write!(f, "{}", self.body),
        }
    }
}

/// A tool entry as written in files and commands.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OccurrenceTool {
    body: BodyUid,
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    occurrence: OccurrencePath,
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    context: OccurrencePath,
}

impl Serialize for CombineTool {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match &self.link {
            None => self.body.serialize(s),
            Some(link) => OccurrenceTool {
                body: self.body,
                occurrence: link.source.clone(),
                context: link.target.clone(),
            }
            .serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for CombineTool {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'v> de::Visitor<'v> for Visitor {
            type Value = CombineTool;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(
                    "a body id like \"F3.b0\" or a body in an occurrence like \
                     {\"body\": \"F3.b0\", \"occurrence\": \"O1\"}",
                )
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<CombineTool, E> {
                text.parse().map(CombineTool::own).map_err(E::custom)
            }
            fn visit_map<A: de::MapAccess<'v>>(self, map: A) -> Result<CombineTool, A::Error> {
                let tool = OccurrenceTool::deserialize(de::value::MapAccessDeserializer::new(map))?;
                Ok(CombineTool::linked(
                    tool.body,
                    OccurrenceLink {
                        source: tool.occurrence,
                        target: tool.context,
                        position: None,
                    },
                ))
            }
        }
        d.deserialize_any(Visitor)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct CombineDef<P = ParamId> {
    /// The body joined, cut or intersected. Left out only by a cut across
    /// the components of an assembly (`cut_scope`), which takes its targets
    /// there instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<BodyUid>,
    pub tools: Vec<CombineTool>,
    pub operation: CombineOperation,
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_tools: bool,
    /// Puts the result into a new component (`isNewComponent` in .f3d imports).
    #[serde(default, skip_serializing_if = "is_false")]
    pub new_component: bool,
    /// Links of tools written as plain ids, by tool (mitcad#104; files of
    /// earlier versions and imports). A tool in an occurrence carries its
    /// own link instead.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tool_links: BTreeMap<BodyUid, OccurrenceLink>,
    /// A cut's clearance in mm (mitcad#2928): temporary copies of the
    /// tools, grown by it on every side, cut in their place, so the cavity
    /// is that much larger than each tool; the tools stay as they are. Left
    /// out or 0: the tools cut as they are. Only a cut takes one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
    /// A join's union stays the target's one body, its pieces that do not
    /// touch separate solids in it, as the files of the importers keep it
    /// (mitcad#2986). Left out: one body per disconnected piece.
    #[serde(default, skip_serializing_if = "is_false")]
    pub one_body: bool,
    /// A cut across the components of an assembly (mitcad#3176): in place
    /// of `target`, the occurrences the tools cut, chosen as an Extrude
    /// cut's are (`extrude_scope`, the Affected components). Each occurrence
    /// is cut in its own coordinates: a component placed once in its
    /// definition, one linked or placed more than once machined in this
    /// assembly only (mitcad#2131); the tool bodies are no targets. Only a
    /// cut takes one. An explicit scope that names its `bodies` cuts only
    /// those, each where it was picked: the Target Bodies of one cutter
    /// across sheet metal and other solids, in one component or in several
    /// occurrences (mitcad#3230).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_scope: Option<super::extrude_scope::CutScope>,
    /// The walls a cut leaves in sheet metal (mitcad#3176, as an Extrude
    /// cut's, mitcad#3088): square to the local sheet faces of each sheet
    /// it cuts, or the tools' own. None: the tools' own walls, the sheet
    /// meaning lost where they are not square to the material (designs
    /// before it). Only a cut takes one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet_walls: Option<super::extrude::SheetWalls>,
    /// Keep Appearances (mitcad#5759): the faces of the result that came
    /// from a tool show that tool's appearance (the tool face's own, else
    /// the tool body's), whether the tool stays or goes; the target's
    /// faces keep the target's. Left out or false: the result shows the
    /// target's appearance alone, as before.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_appearances: bool,
    #[serde(skip)]
    pub marker: PhantomData<P>,
}

impl<P> CombineDef<P> {
    pub const TYPE: &'static str = "combine";
    pub const BASE_NAME: &'static str = "Combine";

    map_params! {
        CombineDef {
            target: copy,
            tools: clone,
            operation: copy,
            keep_tools: copy,
            new_component: copy,
            tool_links: clone,
            clearance: option,
            one_body: copy,
            cut_scope: clone,
            sheet_walls: copy,
            keep_appearances: copy,
            marker: phantom,
        }
    }

    /// The cut's scope across the components of an assembly
    /// (mitcad#3176); none for a join or an intersection.
    pub(crate) fn active_cut_scope(&self) -> Option<&super::extrude_scope::CutScope> {
        (self.operation == CombineOperation::Cut)
            .then_some(self.cut_scope.as_ref())
            .flatten()
    }

    /// The tool bodies, a body in two occurrences twice.
    pub fn tool_bodies(&self) -> impl Iterator<Item = BodyUid> {
        self.tools.iter().map(|t| t.body)
    }

    /// The link a tool is read through: its own, else its `tool_links`
    /// entry; none for a body of the combine's own component.
    pub fn link_of<'a>(&'a self, tool: &'a CombineTool) -> Option<&'a OccurrenceLink> {
        tool.link
            .as_ref()
            .or_else(|| self.tool_links.get(&tool.body))
    }

    /// Every link of the tools, with its body: `tool_links`' and the tools
    /// in occurrences'.
    pub fn links(&self) -> impl Iterator<Item = (BodyUid, &OccurrenceLink)> {
        self.tool_links.iter().map(|(b, l)| (*b, l)).chain(
            self.tools
                .iter()
                .filter_map(|t| t.link.as_ref().map(|l| (t.body, l))),
        )
    }

    /// The same, to change (occurrences moved, copied or reparented).
    pub fn links_mut(&mut self) -> impl Iterator<Item = (BodyUid, &mut OccurrenceLink)> {
        self.tool_links
            .iter_mut()
            .map(|(b, l)| (*b, l))
            .chain(self.tools.iter_mut().filter_map(|t| {
                let body = t.body;
                t.link.as_mut().map(|l| (body, l))
            }))
    }

    /// Whether a tool is read in another component.
    pub fn has_links(&self) -> bool {
        self.links().next().is_some()
    }
}

impl FeatureInfo for CombineDef {
    fn references(&self) -> References {
        let mut references = References::default();
        if let Some(target) = self.target {
            references.body(target);
        }
        for tool in self.tool_bodies() {
            references.body(tool);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        // A cut across components (mitcad#3176) takes its targets from its
        // scope, any other combine one target body.
        if self.cut_scope.is_some() && self.operation != CombineOperation::Cut {
            return Err(SCOPE_CUT_ONLY.to_owned());
        }
        if self.sheet_walls.is_some() && self.operation != CombineOperation::Cut {
            return Err(SHEET_WALLS_CUT_ONLY.to_owned());
        }
        match (self.target, &self.cut_scope) {
            (Some(target), None) => ctx.body(target)?,
            (None, Some(scope)) => {
                scope.check()?;
                if self.new_component {
                    return Err(SCOPE_NEW_COMPONENT.to_owned());
                }
                // Its Target Bodies (mitcad#3230): no tool is one of them.
                if scope
                    .picked_bodies()
                    .iter()
                    .any(|picked| self.tools.iter().any(|tool| tool.body == picked.body))
                {
                    return Err(TARGET_IS_TOOL.to_owned());
                }
            }
            (Some(_), Some(_)) => return Err(SCOPE_AND_TARGET.to_owned()),
            (None, None) => return Err(NO_TARGET.to_owned()),
        }
        if self.tools.is_empty() {
            return Err("no tool bodies selected".to_owned());
        }
        for (i, tool) in self.tools.iter().enumerate() {
            if Some(tool.body) == self.target {
                return Err(format!("body {} is both the target and a tool", tool.body));
            }
            // A body is a tool once where it is read: once per occurrence
            // (mitcad#544).
            let link = self.link_of(tool);
            if self.tools[..i]
                .iter()
                .any(|t| t.body == tool.body && self.link_of(t) == link)
            {
                return Err(format!("body {tool} is listed more than once"));
            }
            ctx.body(tool.body)?;
        }
        if let Some(other) = self
            .tool_links
            .keys()
            .find(|b| !self.tools.iter().any(|t| t.link.is_none() && t.body == **b))
        {
            return Err(format!("body {other} is linked but not a tool"));
        }
        if self.clearance.is_some() && self.operation != CombineOperation::Cut {
            return Err(CLEARANCE_CUT_ONLY.to_owned());
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        match self.clearance.map(value) {
            Some(clearance) if !clearance.is_finite() || clearance < 0.0 => {
                Err(CLEARANCE_NEGATIVE.to_owned())
            }
            _ => Ok(()),
        }
    }

    fn creates_bodies(&self) -> bool {
        // The pieces of a target that a cut splits.
        true
    }

    fn new_component(&self) -> bool {
        self.new_component
    }

    fn changed_bodies(&self) -> ChangedBodies {
        if self.active_cut_scope().is_some() {
            // (Its tools are no targets: `scoped_cut` leaves them out.)
            ChangedBodies::by_scope().leaving_out(self.tool_bodies())
        } else {
            // (The tools are used up in the target.)
            ChangedBodies::these(self.target).using(self.tool_bodies())
        }
    }

    fn stored(&self) -> bool {
        true
    }

    fn names_its_bodies(&self) -> bool {
        self.target.is_some()
    }
}

impl<K: Kernel> Evaluate<K> for CombineDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // A cut across the components of an assembly (mitcad#3176).
        if let Some(scope) = self.active_cut_scope() {
            return self.scoped_cut(ctx, scope);
        }
        let target_uid = self.target.ok_or_else(|| NO_TARGET.to_owned())?;
        // Mesh bodies are refused (mitcad#399).
        let target = ctx.surface_body(target_uid)?;
        let (tools, places) = self.tool_shapes(ctx)?;
        let kernel = ctx.kernel;
        let error = |e: crate::kernel::KernelError| e.to_string();
        let mut changes = Vec::new();
        // Whether the bodies hold material: an empty result of bodies that
        // do is broken, and storing it would replace the target with
        // nothing and remove the tools (mitcad#1273). A cut's or an
        // intersection's pieces are of the target (a sheet's are sheets).
        let target_material = has_solids(kernel, std::iter::once(&target));
        let material = target_material || has_solids(kernel, tools.iter());
        let count = tools.len() + 1;
        let mut sheets = BTreeMap::new();
        match self.operation {
            CombineOperation::Join => {
                let mut all = vec![&target];
                all.extend(tools.iter());
                // (Within the document's join tolerance, mitcad#397.) A
                // union that lost bodies fails naming them (mitcad#4219).
                let mut joined = match ctx.unite(&all) {
                    Ok(joined) => joined,
                    Err(e) => {
                        let order = self.join_order(target_uid, 0..self.tools.len());
                        return Err(self.join_failure(ctx, &order, &e));
                    }
                };
                // Whether no two bodies fused (said below).
                let mut apart = false;
                if material {
                    require_solid(kernel, &joined, || {
                        format!("the join of {count} bodies gave an empty result")
                    })?;
                    // Bodies that do not touch stay separate bodies
                    // (mitcad#2810, mitcad#2986): said.
                    let tolerance = unchanged_tolerance(ctx.join_tolerance());
                    apart = joined_apart(kernel, &all, &joined, tolerance);
                }
                // Sheet metal bodies of this component joined as one sheet
                // where they meet as a sheet and its mirror image or copy
                // (mitcad#1558); otherwise the sheet-domain adapter takes
                // the join, as before.
                if !self.has_links() {
                    let sheet_tools: Vec<(BodyUid, &K::Shape)> = self
                        .tools
                        .iter()
                        .map(|t| t.body)
                        .zip(tools.iter())
                        .collect();
                    match crate::sheet::body_copy::combined(
                        ctx,
                        (target_uid, &target),
                        &sheet_tools,
                        &joined,
                    ) {
                        Some(Ok((state, rebuilt))) => {
                            sheets.insert(target_uid, crate::sheet::SheetChange::Set(state));
                            joined = rebuilt;
                        }
                        Some(Err(why)) => {
                            let change = crate::sheet::body_copy::not_combined(
                                ctx, target_uid, &joined, &why,
                            );
                            sheets.insert(target_uid, change);
                        }
                        None => {}
                    }
                }
                // One body per disconnected piece of the union (mitcad#2986):
                // the piece holding the target keeps its id, the others are
                // bodies of the combine, named as a cut's pieces and kept
                // after upstream edits (mitcad#408). A sheet metal join
                // and one asked to stay one body (an import's) stay one.
                let split = sheets.is_empty() && !self.one_body;
                let mut pieces = if split {
                    target_first(kernel, &target, joined_pieces(kernel, joined))
                } else {
                    vec![joined]
                };
                if split && material && pieces.len() > 1 {
                    // The tools a join leaves apart, said with where they
                    // are and whether they touch the target (mitcad#5701).
                    let tolerance = contact_tolerance(ctx.join_tolerance());
                    let bodies: Vec<BodyUid> = self.tools.iter().map(|t| t.body).collect();
                    let left = tools_left_apart(kernel, &bodies, &tools, &pieces, tolerance);
                    remark_left_apart(ctx, &left, apart);
                    // (mitcad#5717) A tool left apart stays the body it was,
                    // and the target is joined with the tools that fused
                    // only: where a tool touches the target along a line its
                    // faces are tangent to, the union split the narrow band
                    // they share between the two solids, and both pieces
                    // were open there (the reported funnel and two of its
                    // ribs).
                    if let Some(rebuilt) =
                        apart_kept_whole(ctx, &target, &tools, &pieces, &left.clear)
                    {
                        pieces = match rebuilt {
                            Ok(rebuilt) => rebuilt,
                            Err((e, fused)) => {
                                let order = self.join_order(target_uid, fused);
                                return Err(self.join_failure(ctx, &order, &e));
                            }
                        };
                    }
                } else if apart {
                    let message = if self.one_body {
                        JOINED_APART_ONE_BODY
                    } else {
                        JOINED_APART
                    };
                    ctx.remark(message, Vec::new());
                }
                for (id, piece) in ctx.piece_ids_first_own(target_uid, pieces) {
                    changes.push(BodyChange::Set(id, piece));
                }
            }
            CombineOperation::Cut | CombineOperation::Intersect => {
                let tool = united_tools(kernel, &tools)?;
                let verb = if self.operation == CombineOperation::Cut {
                    "cut"
                } else {
                    "intersection"
                };
                let op = if self.operation == CombineOperation::Cut {
                    BooleanOp::Cut
                } else {
                    BooleanOp::Intersect
                };
                let result = kernel.boolean(op, &[&target], &tool).map_err(error)?;
                let pieces: Vec<K::Shape> = result.pieces.into_iter().map(|p| p.shape).collect();
                // A piece without material is broken; no piece at all is a
                // target the tools cover (a cut) or miss (an intersection).
                if target_material {
                    for piece in &pieces {
                        require_solid(kernel, piece, || {
                            format!("the {verb} of {count} bodies gave an empty result")
                        })?;
                    }
                }
                if op == BooleanOp::Intersect {
                    // A target lying wholly inside the tools is touched,
                    // its one piece the target with its names (mitcad#1534);
                    // one the tools only touch or miss leaves no piece.
                    if !result.touched[0] || pieces.is_empty() {
                        return Err(self.no_common_volume(ctx, target_uid, &target, &tools));
                    }
                    let common = if pieces.len() == 1 {
                        pieces.into_iter().next().expect("one piece")
                    } else {
                        let refs: Vec<&K::Shape> = pieces.iter().collect();
                        kernel.unite(&refs).map_err(error)?
                    };
                    if target_material {
                        require_solid(kernel, &common, || {
                            format!("the {verb} of {count} bodies gave an empty result")
                        })?;
                        // A target lying wholly inside the tools is kept
                        // whole (mitcad#2810): said, the result kept.
                        let tolerance = unchanged_tolerance(ctx.join_tolerance());
                        if kept_whole(kernel, &target, &common, tolerance) {
                            let message = if self.keep_tools {
                                INTERSECT_WHOLE
                            } else {
                                INTERSECT_WHOLE_TOOLS_GONE
                            };
                            ctx.remark(message, target_place(kernel, &target));
                        }
                    }
                    changes.push(BodyChange::Set(target_uid, common));
                } else if result.touched[0] {
                    // Needles a cut leaves are lumps of the first piece.
                    let pieces = super::base::lump_needles(kernel, pieces);
                    // The pieces' ids (mitcad#408); none left for the target
                    // (the tools cover it all) removes it.
                    let named = ctx.piece_ids(target_uid, pieces);
                    if !named.iter().any(|(id, _)| *id == target_uid) {
                        changes.push(BodyChange::Remove(target_uid));
                    }
                    for (id, piece) in named {
                        changes.push(BodyChange::Set(id, piece));
                    }
                } else {
                    // A cut that removes no material leaves the target as
                    // it was (the kernel's test of its volume, within its
                    // tolerance; a tool touching a face only): said, the
                    // result kept (mitcad#2810).
                    let message = if self.keep_tools {
                        CUT_UNCHANGED
                    } else {
                        CUT_UNCHANGED_TOOLS_GONE
                    };
                    ctx.remark(message, target_place(kernel, &target));
                }
            }
        }
        // The faces of the tools keep their appearance (mitcad#5759),
        // read before the tools go.
        let kept_faces = if self.keep_appearances {
            let sources: Vec<(BodyUid, &K::Shape)> = self
                .tools
                .iter()
                .map(|t| t.body)
                .zip(tools.iter())
                .collect();
            super::kept_faces::kept_faces(
                kernel,
                &super::kept_faces::set_shapes(&changes),
                &sources,
                &[&target],
            )
        } else {
            BTreeMap::new()
        };
        self.consume_tools(&mut changes);
        Ok(FeatureOutput {
            changes,
            sheets,
            kept_faces,
            // Where the tools of other components came from, for what is
            // known of them only (a threaded hole's bore, mitcad#7251).
            extras: Extras {
                derived_places: places,
                ..Extras::default()
            },
            ..FeatureOutput::default()
        })
    }
}

impl CombineDef {
    /// The tool bodies in the combine's coordinates, each where it was
    /// picked; a cut's clearance (mitcad#2928) grows copies of them, the
    /// tools staying as they are. With them, where one is read in another
    /// component, what took each there.
    fn tool_shapes<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<(Vec<K::Shape>, Vec<Transform>), String> {
        let mut tools = Vec::with_capacity(self.tools.len());
        let mut places = Vec::with_capacity(self.tools.len());
        for tool in &self.tools {
            let (shape, place) = match self.link_of(tool) {
                Some(link) => linked_tool(ctx, tool, link)?,
                None => (ctx.surface_body(tool.body)?, Transform::IDENTITY),
            };
            tools.push(shape);
            places.push(place);
        }
        if !self.has_links() {
            places.clear();
        }
        let tools = match self.clearance {
            Some(id) if self.operation == CombineOperation::Cut => {
                let clearance = ctx.param(id)?;
                if !clearance.is_finite() || clearance < 0.0 {
                    return Err(CLEARANCE_NEGATIVE.to_owned());
                }
                if clearance > 0.0 {
                    grown_tools(ctx, &tools, clearance)?
                } else {
                    tools
                }
            }
            _ => tools,
        };
        Ok((tools, places))
    }

    /// Removes the tool bodies unless they are kept: a body that is a tool
    /// in two occurrences goes once.
    fn consume_tools<S>(&self, changes: &mut Vec<BodyChange<S>>) {
        if self.keep_tools {
            return;
        }
        let mut removed: Vec<BodyUid> = Vec::new();
        for body in self.tool_bodies() {
            if !removed.contains(&body) {
                removed.push(body);
                changes.push(BodyChange::Remove(body));
            }
        }
    }

    /// A cut across the components of an assembly (mitcad#3176): the tools,
    /// united, cut the occurrences of the scope each in its own coordinates,
    /// as an Extrude cut's scope does (`extrude_scope`: a component placed
    /// once in its definition, one linked or placed more than once machined
    /// in this assembly only, mitcad#2131). The tool bodies are left out of
    /// the targets. The sheet-domain adapter rebuilds each sheet it cuts with
    /// the walls `sheet_walls` chooses (`sheet::rederive`).
    fn scoped_cut<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        scope: &super::extrude_scope::CutScope,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        let mut discovery = scope.discover(ctx)?;
        let (tools, _) = self.tool_shapes(ctx)?;
        let tool = united_tools(ctx.kernel, &tools)?;
        let tool_bodies: Vec<BodyUid> = self.tool_bodies().collect();
        discovery.leave_out(&tool_bodies);
        // The bodies the cut may change, as they are before it: their faces
        // are no tool's (Keep Appearances, mitcad#5759).
        let targets = if self.keep_appearances {
            discovery.target_shapes()
        } else {
            Vec::new()
        };
        let mut output = scope.apply(ctx, discovery, tool)?;
        if self.keep_appearances {
            let sources: Vec<(BodyUid, &K::Shape)> = self
                .tools
                .iter()
                .map(|t| t.body)
                .zip(tools.iter())
                .collect();
            let own: Vec<&K::Shape> = targets.iter().collect();
            output.kept_faces = super::kept_faces::kept_faces(
                ctx.kernel,
                &super::kept_faces::set_shapes(&output.changes),
                &sources,
                &own,
            );
        }
        self.consume_tools(&mut output.changes);
        Ok(output)
    }

    /// The bodies of a Join's union in the order it was given them: the
    /// target, then the tools at the places `tools`.
    fn join_order(&self, target: BodyUid, tools: impl IntoIterator<Item = usize>) -> Vec<BodyUid> {
        std::iter::once(target)
            .chain(tools.into_iter().map(|i| self.tools[i].body))
            .collect()
    }

    /// The error of a Join whose union failed (mitcad#4219). Where the
    /// geometry kernel lists the bodies the union lost
    /// ([`crate::kernel::KernelError::union_lost_inputs`], in the order it
    /// was given them, `order`: the target first), the message names them and
    /// what they could not be joined to as the browser names them, and
    /// says what to do: move the body a little, or join it in a Combine of
    /// its own when it is one of several tools. Its places are the points
    /// inside the lost bodies the kernel gave; its detail names the bodies
    /// by their ids and keeps the kernel's. Where the kernel lists the
    /// bodies it could not join to each other instead
    /// ([`crate::kernel::KernelError::union_unjoined_inputs`],
    /// mitcad#6829), the message names those ([`Self::not_joined`]). Any
    /// other failure is the kernel's as it was.
    fn join_failure<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        order: &[BodyUid],
        error: &crate::kernel::KernelError,
    ) -> String {
        let text = error.to_string();
        let target = order[0];
        let mut lost: Vec<BodyUid> = Vec::new();
        for i in crate::kernel::KernelError::union_lost_inputs(&text) {
            if let Some(body) = order.get(i)
                && !lost.contains(body)
            {
                lost.push(*body);
            }
        }
        if lost.is_empty() {
            let unjoined: Vec<BodyUid> = crate::kernel::KernelError::union_unjoined_inputs(&text)
                .into_iter()
                .filter_map(|i| order.get(i).copied())
                .collect();
            return if unjoined.is_empty() {
                text
            } else {
                self.not_joined(ctx, target, &unjoined, &text)
            };
        }
        let kernel = crate::notice::FeatureError::from_text(&text);
        let target_lost = lost.contains(&target);
        let tool_name = |body: BodyUid| {
            ctx.body_label(body)
                .unwrap_or_else(|| "a tool body".to_owned())
        };
        let target_name = || {
            ctx.body_label(target)
                .unwrap_or_else(|| "the target body".to_owned())
        };
        let lost_names: Vec<String> = lost
            .iter()
            .map(|body| {
                if *body == target {
                    target_name()
                } else {
                    tool_name(*body)
                }
            })
            .collect();
        let kept_tools: Vec<BodyUid> = self
            .tools
            .iter()
            .map(|tool| tool.body)
            .filter(|body| !lost.contains(body))
            .fold(Vec::new(), |mut kept, body| {
                if !kept.contains(&body) {
                    kept.push(body);
                }
                kept
            });
        let other = if !target_lost {
            target_name()
        } else if let [tool] = kept_tools.as_slice() {
            tool_name(*tool)
        } else {
            "the tool bodies".to_owned()
        };
        let lost_list = name_list(&lost_names);
        let several_tools = self.tools.len() > 1 && !target_lost;
        let message = if lost.len() > 1 {
            format!(
                "{lost_list} could not be joined to {other}: the joined body would leave them out, as can happen where their faces touch or lie exactly on each other; move them by a small amount or join them in a separate Combine"
            )
        } else if several_tools {
            format!(
                "{lost_list} could not be joined to {other}: the joined body would leave it out, as can happen where their faces touch or lie exactly on each other; move it by a small amount or join it in a separate Combine"
            )
        } else {
            format!(
                "{lost_list} could not be joined to {other}: the joined body would leave it out, as can happen where their faces touch or lie exactly on each other; move it by a small amount"
            )
        };
        let detail = format!(
            "the union of target {target} and tools {} lost {}: {}",
            self.tool_ids(),
            body_ids(&lost),
            kernel_reason(&kernel)
        );
        join_failure_text(message, detail, kernel)
    }

    /// The error of a Join whose union could not be made because the bodies
    /// `unjoined` could not be joined to each other (mitcad#6829: "the
    /// union failed" alone told a reporter nothing): they are named as the
    /// browser names them, at most [`NAMED_BODIES`] of them, with what to
    /// try. `text`: the kernel's error.
    fn not_joined<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        target: BodyUid,
        unjoined: &[BodyUid],
        text: &str,
    ) -> String {
        let mut names: Vec<String> = unjoined
            .iter()
            .map(|body| {
                ctx.body_label(*body).unwrap_or_else(|| {
                    if *body == target {
                        "the target body".to_owned()
                    } else {
                        "a tool body".to_owned()
                    }
                })
            })
            .collect();
        let message = if let ([first, _], [first_name, second_name]) = (unjoined, names.as_slice())
            && *first == target
        {
            if self.tools.len() > 1 {
                format!(
                    "{second_name} could not be joined to {first_name}: no joined body could be made of them, as can happen where their faces nearly lie on each other; move one of them by a small amount or leave the tool out"
                )
            } else {
                format!(
                    "{second_name} could not be joined to {first_name}: no joined body could be made of them, as can happen where their faces nearly lie on each other; move one of them by a small amount"
                )
            }
        } else if names.len() > NAMED_BODIES + 1 {
            let plural_count = names.len() - NAMED_BODIES;
            names.truncate(NAMED_BODIES);
            let named = names.join(", ");
            format!(
                "{named} and {plural_count} other bodies could not be joined to each other: no joined body could be made of them, as can happen where their faces nearly lie on each other; move them by a small amount or join fewer bodies at a time"
            )
        } else {
            let named = name_list(&names);
            format!(
                "{named} could not be joined to each other: no joined body could be made of them, as can happen where their faces nearly lie on each other; move them by a small amount or join fewer bodies at a time"
            )
        };
        let kernel = crate::notice::FeatureError::from_text(text);
        let detail = format!(
            "the union of target {target} and tools {} could not join {} to each other: {}",
            self.tool_ids(),
            body_ids(unjoined),
            kernel_reason(&kernel)
        );
        join_failure_text(message, detail, kernel)
    }

    /// The error of an Intersect that leaves no solid (mitcad#7493). A
    /// target without a solid, or tools none of which has one, can share no
    /// volume wherever they lie: the message names those surface bodies as
    /// the browser names them and says what to pick instead; its places are
    /// their boxes. Surfaces beside a solid among the tools are not named
    /// (that solid may meet the target), and a kernel that cannot count
    /// solids names none: then the bodies do not intersect.
    fn no_common_volume<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        target_uid: BodyUid,
        target: &K::Shape,
        tools: &[K::Shape],
    ) -> String {
        let kernel = ctx.kernel;
        let mut surfaces: Vec<(BodyUid, &K::Shape)> = Vec::new();
        if !has_solids(kernel, std::iter::once(target)) {
            surfaces.push((target_uid, target));
        }
        if !has_solids(kernel, tools.iter()) {
            surfaces.extend(self.tool_bodies().zip(tools.iter()));
        }
        if surfaces.is_empty() {
            return "the target and the tool bodies do not intersect".to_owned();
        }
        // (A body that is a tool in two occurrences is named once.)
        let mut bodies: Vec<BodyUid> = Vec::new();
        for (body, _) in &surfaces {
            if !bodies.contains(body) {
                bodies.push(*body);
            }
        }
        let names: Vec<String> = bodies
            .iter()
            .map(|body| {
                ctx.body_label(*body).unwrap_or_else(|| {
                    if *body == target_uid {
                        "the target body".to_owned()
                    } else {
                        "a tool body".to_owned()
                    }
                })
            })
            .collect();
        let message = if let [name] = names.as_slice() {
            format!(
                "{name} is a surface body, which has no volume; Intersect needs solid bodies that overlap: pick a solid body instead, or make this one solid with Thicken first"
            )
        } else {
            let mut named = names[..names.len().min(NAMED_BODIES)].join(", ");
            if names.len() > NAMED_BODIES {
                named.push_str(", …");
            }
            format!(
                "Intersect needs solid bodies that overlap, and these are surface bodies, which have no volume: {named}. Pick solid bodies instead, or make these solid with Thicken first"
            )
        };
        let detail = format!(
            "the intersection of target {target_uid} and tools {} has no solid: Intersect needs solid bodies that overlap, and surface bodies have no volume ({})",
            self.tool_ids(),
            body_ids(&bodies)
        );
        let mut failure = crate::notice::FeatureError::new(message).with_detail(detail);
        for (_, shape) in surfaces {
            for place in target_place(kernel, shape) {
                failure = failure.at(place);
            }
        }
        failure.text()
    }

    /// The tools' ids, for an error's detail.
    fn tool_ids(&self) -> String {
        let ids: Vec<String> = self.tools.iter().map(ToString::to_string).collect();
        ids.join(", ")
    }
}

/// The bodies' ids, for an error's detail.
fn body_ids(bodies: &[BodyUid]) -> String {
    let ids: Vec<String> = bodies.iter().map(ToString::to_string).collect();
    ids.join(", ")
}

/// The kernel's own text of a failure for an error's detail: its detail,
/// else its message.
fn kernel_reason(kernel: &crate::notice::FeatureError) -> &str {
    if kernel.detail.is_empty() {
        &kernel.message
    } else {
        &kernel.detail
    }
}

/// The text of a failed Join's error: `message` for the person, `detail`
/// for agents and the kernel's places.
fn join_failure_text(
    message: String,
    detail: String,
    kernel: crate::notice::FeatureError,
) -> String {
    let mut failure = crate::notice::FeatureError::new(message).with_detail(detail);
    for place in kernel.places {
        failure = failure.at(place);
    }
    failure.text()
}

/// How many bodies the message of a Join that could not be made names
/// before it counts the rest (mitcad#6829), and that of an Intersect of
/// surface bodies before it leaves the rest out (mitcad#7493).
const NAMED_BODIES: usize = 4;

/// Names as a person reads a list of them: "A", "A and B", "A, B and C".
fn name_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The tools of a cut or an intersection as one shape: the one tool, or
/// their union, which must hold material where they do.
pub(crate) fn united_tools<K: Kernel>(kernel: &K, tools: &[K::Shape]) -> Result<K::Shape, String> {
    if let [tool] = tools {
        return Ok(tool.clone());
    }
    let refs: Vec<&K::Shape> = tools.iter().collect();
    let united = kernel.unite(&refs).map_err(|e| e.to_string())?;
    if has_solids(kernel, tools.iter()) {
        require_solid(kernel, &united, || {
            format!(
                "the union of the {} tool bodies gave an empty result",
                tools.len()
            )
        })?;
    }
    Ok(united)
}

/// Whether any of the shapes holds a solid, or may (a kernel that cannot
/// count solids).
fn has_solids<'a, K: Kernel>(kernel: &K, shapes: impl IntoIterator<Item = &'a K::Shape>) -> bool
where
    K::Shape: 'a,
{
    shapes
        .into_iter()
        .any(|shape| !matches!(kernel.solid_count(shape), Ok(0)))
}

/// Fails a result of bodies with material that holds no solid (mitcad#1273:
/// a union that came out empty was stored as the target's shape, and the
/// tools it consumed were removed, so the model vanished without an error).
/// A kernel that cannot count solids lets the result pass.
fn require_solid<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    message: impl FnOnce() -> String,
) -> Result<(), String> {
    match kernel.solid_count(shape) {
        Ok(0) => Err(message()),
        _ => Ok(()),
    }
}

/// The disconnected pieces of a join's union (mitcad#2986): its solids
/// where the kernel counts several and they hold all of its faces (solids
/// that touch only along an edge or at a point are pieces of their own, as
/// a feature's join makes them, mitcad#2127); else the union whole (one
/// solid, sheet faces beside the solids, or a kernel that cannot count).
fn joined_pieces<K: Kernel>(kernel: &K, joined: K::Shape) -> Vec<K::Shape> {
    match kernel.solid_count(&joined) {
        Ok(n) if n > 1 => super::base::body_lumps(kernel, &joined),
        _ => vec![joined],
    }
}

/// The names of each face of a shape, read alone where the kernel can
/// ([`Kernel::face_name_lists`]): [`Kernel::faces`] measures every face's
/// area too, a costly step for a join of hundreds of bodies (mitcad#6061).
/// None for a shape the kernel does not list.
pub(crate) fn face_names<K: Kernel>(kernel: &K, shape: &K::Shape) -> Vec<Vec<String>> {
    kernel.face_name_lists(shape).unwrap_or_else(|_| {
        kernel
            .faces(shape)
            .map(|faces| faces.into_iter().map(|face| face.names).collect())
            .unwrap_or_default()
    })
}

/// Every name of a shape's faces ([`face_names`]).
fn face_name_set<K: Kernel>(kernel: &K, shape: &K::Shape) -> BTreeSet<String> {
    face_names(kernel, shape).into_iter().flatten().collect()
}

/// The pieces of a join with the one holding the target first
/// (mitcad#2986), the others in their order: of the pieces whose box holds
/// the target's (within 0.001 mm), the one with the most faces named as
/// the target's (none are left of a target inside a tool: the first such
/// piece then). The order stays when no piece can be told.
fn target_first<K: Kernel>(
    kernel: &K,
    target: &K::Shape,
    mut pieces: Vec<K::Shape>,
) -> Vec<K::Shape> {
    if pieces.len() < 2 {
        return pieces;
    }
    const SLACK: f64 = 1.0e-3;
    let target_box = kernel.bounding_box(target).ok().flatten();
    let holds = |piece: &K::Shape| match (&target_box, kernel.bounding_box(piece)) {
        (Some(t), Ok(Some(p))) => {
            (0..3).all(|k| p.min[k] <= t.min[k] + SLACK && t.max[k] <= p.max[k] + SLACK)
        }
        // Boxes the kernel does not give rule no piece out.
        _ => true,
    };
    let candidates: Vec<usize> = (0..pieces.len()).filter(|k| holds(&pieces[*k])).collect();
    let chosen = if candidates.len() > 1 {
        let names = face_name_set(kernel, target);
        let shared = |k: usize| {
            face_names(kernel, &pieces[k])
                .iter()
                .filter(|face| face.iter().any(|n| names.contains(n)))
                .count()
        };
        // The most shared names; of equals, the first.
        candidates
            .iter()
            .copied()
            .max_by_key(|k| (shared(*k), std::cmp::Reverse(*k)))
    } else {
        candidates.first().copied()
    };
    if let Some(k) = chosen
        && k > 0
    {
        let piece = pieces.remove(k);
        pieces.insert(0, piece);
    }
    pieces
}

// The tools a join leaves apart (mitcad#5701, GitHub mitcad/Mitcad#1786:
// ribs standing on a funnel's wall along a line, joined with a tab that
// overlaps it; the tab fused, the ribs stayed bodies of their own and the
// preview said nothing).

/// How far apart (mm) a piece a join leaves and the target's piece may be
/// measured and still count as touching: the measurement's own noise, or
/// the document's join tolerance (mitcad#298) where it is larger. It only
/// chooses the words of the remark; what fuses is the union's.
pub const CONTACT_TOLERANCE: f64 = 1.0e-4;

fn contact_tolerance(join_tolerance: Option<f64>) -> f64 {
    join_tolerance.map_or(CONTACT_TOLERANCE, |t| t.max(CONTACT_TOLERANCE))
}

/// The pieces apart measured against the target's at most: a join of many
/// tools that miss it says the rest without measuring them.
const MEASURED_PIECES: usize = 32;

/// How a piece a join leaves apart lies against the target's piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Contact {
    /// It touches it along an edge, a line or at a point (within the
    /// contact tolerance), sharing no face and no material.
    Touching,
    /// It does not touch it.
    Apart,
    /// The kernel could not measure (or the piece was not measured).
    Unknown,
}

/// The tool bodies a join leaves apart, counted by how they lie against
/// the target's piece, with the boxes of their pieces.
#[derive(Debug, Default)]
struct LeftApart {
    touching: (usize, Vec<crate::notice::NoticePlace>),
    apart: (usize, Vec<crate::notice::NoticePlace>),
    unknown: (usize, Vec<crate::notice::NoticePlace>),
    /// The pieces measured not to touch the target's, by index.
    clear: BTreeSet<usize>,
}

impl LeftApart {
    fn kind_mut(&mut self, contact: Contact) -> &mut (usize, Vec<crate::notice::NoticePlace>) {
        match contact {
            Contact::Touching => &mut self.touching,
            Contact::Apart => &mut self.apart,
            Contact::Unknown => &mut self.unknown,
        }
    }
}

/// The tool bodies (`bodies[i]` of `tools[i]`, each body counted once) a
/// join's union leaves in pieces other than the target's (`pieces[0]`,
/// [`target_first`]): a tool belongs to the piece with the most faces
/// named as its own (of equals, the first, so a tool that cannot be told
/// is not said to be apart). A piece that holds no tool (a solid of a
/// target that was several before) is not the tools' and is left out.
/// Each piece of tools is measured against the target's piece
/// ([`Kernel::touch_within`]): touching within `tolerance` or reaching
/// into it, apart, or unknown where the kernel does not measure. (Not how
/// far apart they are, mitcad#6061: the words need only whether they touch,
/// and the exact distance to a target of thousands of faces is costly.)
fn tools_left_apart<K: Kernel>(
    kernel: &K,
    bodies: &[BodyUid],
    tools: &[K::Shape],
    pieces: &[K::Shape],
    tolerance: f64,
) -> LeftApart {
    let mut left = LeftApart::default();
    if pieces.len() < 2 {
        return left;
    }
    let names = |shape: &K::Shape| face_name_set(kernel, shape);
    let piece_names: Vec<BTreeSet<String>> = pieces.iter().map(names).collect();
    // The tools of each piece apart, by piece.
    let mut held: BTreeMap<usize, usize> = BTreeMap::new();
    let mut seen: Vec<BodyUid> = Vec::new();
    for (body, tool) in bodies.iter().zip(tools) {
        if seen.contains(body) {
            continue;
        }
        seen.push(*body);
        let own = names(tool);
        if own.is_empty() {
            continue;
        }
        let shared = |k: usize| piece_names[k].intersection(&own).count();
        let best = (0..pieces.len()).max_by_key(|k| (shared(*k), std::cmp::Reverse(*k)));
        if let Some(k) = best
            && k > 0
            && shared(k) > 0
        {
            *held.entry(k).or_default() += 1;
        }
    }
    for (measured, (k, count)) in held.into_iter().enumerate() {
        let contact = if measured >= MEASURED_PIECES {
            Contact::Unknown
        } else {
            match kernel.touch_within(&pieces[k], &pieces[0], tolerance) {
                Ok(true) => Contact::Touching,
                Ok(false) => Contact::Apart,
                Err(_) => Contact::Unknown,
            }
        };
        if contact == Contact::Apart {
            left.clear.insert(k);
        }
        let kind = left.kind_mut(contact);
        kind.0 += count;
        if let Ok(Some(b)) = kernel.bounding_box(&pieces[k]) {
            kind.1.push(crate::notice::NoticePlace::Box {
                min: b.min,
                max: b.max,
            });
        }
    }
    left
}

/// The pieces of a join made again ([`apart_kept_whole`]), or the kernel's
/// error with the tools its union was given after the target.
type Rebuilt<S> = Result<Vec<S>, (crate::kernel::KernelError, Vec<usize>)>;

/// The pieces of a join (`pieces`, the target's first, [`target_first`])
/// with each piece that holds one tool alone (the tool belongs to the
/// piece with the most faces named as its own, as in [`tools_left_apart`])
/// replaced by that tool as it was, and the target's pieces made again as
/// the union of the target and the tools no piece of their own holds
/// (mitcad#5717). A piece of several tools stays as the union made it.
/// None where no piece holds one tool alone, or where the union made again
/// has not as many pieces as the union's pieces that hold no tool of their
/// own (the union's pieces then stand as they were); the kernel's error
/// where that union fails, with the tools it was given after the target, by
/// their places, so that the bodies its error lists can be named
/// (mitcad#6829). Where no piece of tools touches the target's
/// (`clear`, [`LeftApart`]), the union split nothing between them: the
/// target's pieces stand as the first union made them, and that union,
/// the longest step of a join of many bodies, is not made a second time
/// (mitcad#6061).
fn apart_kept_whole<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    target: &K::Shape,
    tools: &[K::Shape],
    pieces: &[K::Shape],
    clear: &BTreeSet<usize>,
) -> Option<Rebuilt<K::Shape>> {
    if pieces.len() < 2 {
        return None;
    }
    let kernel = ctx.kernel;
    let names = |shape: &K::Shape| face_name_set(kernel, shape);
    let piece_names: Vec<BTreeSet<String>> = pieces.iter().map(names).collect();
    let target_names = names(target);
    // The tools of each piece other than the target's that holds no face
    // of the target (a solid of a target of several), and the tools of the
    // target's pieces (or of none that can be told).
    let mut of_piece: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut fused: Vec<usize> = Vec::new();
    for (i, tool) in tools.iter().enumerate() {
        let own = names(tool);
        let shared = |k: usize| piece_names[k].intersection(&own).count();
        let best = (0..pieces.len()).max_by_key(|k| (shared(*k), std::cmp::Reverse(*k)));
        match best {
            Some(k) if k > 0 && shared(k) > 0 && piece_names[k].is_disjoint(&target_names) => {
                of_piece.entry(k).or_default().push(i)
            }
            _ => fused.push(i),
        }
    }
    if !of_piece.values().any(|held| held.len() == 1) {
        return None;
    }
    let own = if !fused.is_empty() && of_piece.keys().all(|k| clear.contains(k)) {
        (0..pieces.len())
            .filter(|k| !of_piece.contains_key(k))
            .map(|k| pieces[k].clone())
            .collect()
    } else {
        let mut parts: Vec<&K::Shape> = vec![target];
        parts.extend(fused.iter().map(|i| &tools[*i]));
        let joined = if parts.len() == 1 {
            target.clone()
        } else {
            match ctx.unite(&parts) {
                Ok(joined) => joined,
                Err(e) => return Some(Err((e, fused))),
            }
        };
        target_first(kernel, target, joined_pieces(kernel, joined))
    };
    if own.len() != pieces.len() - of_piece.len() {
        return None;
    }
    let mut out = own;
    for (k, held) in &of_piece {
        out.push(if let [alone] = held.as_slice() {
            tools[*alone].clone()
        } else {
            pieces[*k].clone()
        });
    }
    Some(Ok(out))
}

/// Says which tools a join left apart (mitcad#5701), each kind a remark
/// with the boxes of its pieces: tools that touch the target only along an
/// edge, a line or at a point, tools that do not touch it, and tools the
/// kernel could not measure. A join that fused nothing and leaves no tool
/// touching says [`JOINED_APART`] as before (mitcad#2810).
fn remark_left_apart<K: Kernel>(ctx: &mut EvalContext<'_, K>, left: &LeftApart, all_apart: bool) {
    if all_apart && left.touching.0 == 0 {
        ctx.remark(JOINED_APART, Vec::new());
        return;
    }
    let kinds = [
        (&left.touching, Contact::Touching),
        (&left.apart, Contact::Apart),
        (&left.unknown, Contact::Unknown),
    ];
    for ((count, places), contact) in kinds {
        if *count > 0 {
            ctx.remark(left_apart_message(contact, *count), places.clone());
        }
    }
}

/// A tool body that touches the target only along an edge, a line or at a
/// point (mitcad#5701).
pub const TOOL_TOUCHING_ONLY: &str = "A tool body touches the target body only along an edge, a line or at a point, so it stays a separate body: bodies join only where they overlap or share a face. Make it overlap the target body a little to join it.";
/// A tool body that does not touch the target while others fused with it
/// (mitcad#5701).
pub const TOOL_NOT_TOUCHING: &str = "A tool body does not touch the target body, so it stays a separate body. Move it onto the target body to join it, or leave it out of the tools.";
/// A tool body left apart that the kernel could not measure (mitcad#5701).
pub const TOOL_LEFT_APART: &str = "A tool body stays a separate body: it does not overlap the target body or share a face with it.";

/// The remark of `count` tool bodies a join left apart, lying against the
/// target as `contact` says (mitcad#5701): a whole message for one and a
/// plural template for several.
fn left_apart_message(contact: Contact, count: usize) -> String {
    if count == 1 {
        return match contact {
            Contact::Touching => TOOL_TOUCHING_ONLY,
            Contact::Apart => TOOL_NOT_TOUCHING,
            Contact::Unknown => TOOL_LEFT_APART,
        }
        .to_owned();
    }
    let plural_count = count;
    match contact {
        Contact::Touching => format!(
            "{plural_count} tool bodies touch the target body only along an edge, a line or at a point, so they stay separate bodies: bodies join only where they overlap or share a face. Make them overlap the target body a little to join them."
        ),
        Contact::Apart => format!(
            "{plural_count} tool bodies do not touch the target body, so they stay separate bodies. Move them onto the target body to join them, or leave them out of the tools."
        ),
        Contact::Unknown => format!(
            "{plural_count} tool bodies stay separate bodies: they do not overlap the target body or share a face with it."
        ),
    }
}

/// The remark of a join that left `count` tool bodies apart touching the
/// target only along an edge, a line or at a point (mitcad#5701).
pub fn tools_touching_only(count: usize) -> String {
    left_apart_message(Contact::Touching, count)
}

/// The remark of a join that left `count` tool bodies apart that do not
/// touch the target (mitcad#5701).
pub fn tools_not_touching(count: usize) -> String {
    left_apart_message(Contact::Apart, count)
}

/// The remark of a join that left `count` tool bodies apart where the
/// kernel could not measure them (mitcad#5701).
pub fn tools_left_apart_unmeasured(count: usize) -> String {
    left_apart_message(Contact::Unknown, count)
}

// What a Combine that succeeds but leaves the solid geometry as it was
// says (mitcad#2810): a remark, information shown in its panel and once
// in the message area when it is applied, never on a recompute; the
// result and Keep Tools stay as they are.

/// A join of bodies that do not touch (mitcad#2986: they stay separate
/// bodies).
pub const JOINED_APART: &str =
    "The bodies do not touch, so the join changes no geometry: they stay separate bodies.";
/// The same of a join that keeps its union one body (`one_body`, an
/// import's, mitcad#2986).
pub const JOINED_APART_ONE_BODY: &str = "The bodies do not touch, so the join changes no geometry: the separate solids are now in one body.";
/// A cut that removes no material, with Keep Tools on.
pub const CUT_UNCHANGED: &str = "The tools remove no material, so the target body is unchanged.";
/// The same with Keep Tools off.
pub const CUT_UNCHANGED_TOOLS_GONE: &str = "The tools remove no material, so the target body is unchanged; the tool bodies are removed as Keep Tools is off.";
/// An intersection whose target lies wholly inside the tools, with Keep
/// Tools on.
pub const INTERSECT_WHOLE: &str =
    "The target body lies wholly inside the tools, so it is unchanged.";
/// The same with Keep Tools off.
pub const INTERSECT_WHOLE_TOOLS_GONE: &str = "The target body lies wholly inside the tools, so it is unchanged; the tool bodies are removed as Keep Tools is off.";

/// The thickness of material (mm) under which a Combine's result counts
/// as its bodies unchanged: a volume that differs by less than it times
/// the surface area. The document's join tolerance (mitcad#298) where it
/// is larger.
pub const UNCHANGED_TOLERANCE: f64 = 1.0e-6;

fn unchanged_tolerance(join_tolerance: Option<f64>) -> f64 {
    join_tolerance.map_or(UNCHANGED_TOLERANCE, |t| t.max(UNCHANGED_TOLERANCE))
}

/// Whether a join only gathered its bodies into one (mitcad#2810): each
/// holds solids and the union holds as many as they do together, so no
/// two fused (the union fuses bodies within the join tolerance too), and,
/// where the kernel measures, its volume is theirs together within the
/// tolerance. An equal volume alone proves nothing (a tool inside the
/// target); a kernel that cannot count solids says no.
fn joined_apart<K: Kernel>(
    kernel: &K,
    bodies: &[&K::Shape],
    joined: &K::Shape,
    tolerance: f64,
) -> bool {
    let mut before = 0;
    for body in bodies {
        match kernel.solid_count(body) {
            Ok(0) | Err(_) => return false,
            Ok(n) => before += n,
        }
    }
    if bodies.len() < 2 || kernel.solid_count(joined).ok() != Some(before) {
        return false;
    }
    let parts: Result<Vec<_>, _> = bodies.iter().map(|b| kernel.mass_properties(b)).collect();
    match (parts, kernel.mass_properties(joined)) {
        (Ok(parts), Ok(whole)) => {
            let volume: f64 = parts.iter().map(|p| p.volume).sum();
            let area: f64 = parts.iter().map(|p| p.area).sum();
            (whole.volume - volume).abs() <= tolerance * area
        }
        // Counted but not measured: the solids' count decides.
        _ => true,
    }
}

/// Whether an intersection's common volume is its whole target
/// (mitcad#2810: a target lying wholly inside the tools): its box the
/// target's, as many solids where the kernel counts them, and the same
/// volume within the tolerance times the target's area (the common volume
/// lies inside the target, so an equal one leaves none of it out). A
/// kernel that cannot measure says no.
fn kept_whole<K: Kernel>(kernel: &K, target: &K::Shape, common: &K::Shape, tolerance: f64) -> bool {
    // The box first, the cheaper test: a smaller common volume mostly has
    // a smaller box (only a necessary condition, so a loose bound).
    let slack = tolerance.max(1.0e-3);
    match (kernel.bounding_box(target), kernel.bounding_box(common)) {
        (Ok(Some(a)), Ok(Some(b))) => {
            if (0..3)
                .any(|k| (a.min[k] - b.min[k]).abs() > slack || (a.max[k] - b.max[k]).abs() > slack)
            {
                return false;
            }
        }
        (Ok(_), Ok(_)) => return false,
        _ => {}
    }
    if let (Ok(a), Ok(b)) = (kernel.solid_count(target), kernel.solid_count(common))
        && a != b
    {
        return false;
    }
    match (
        kernel.mass_properties(target),
        kernel.mass_properties(common),
    ) {
        (Ok(t), Ok(c)) => t.volume > 0.0 && (t.volume - c.volume).abs() <= tolerance * t.area,
        _ => false,
    }
}

/// Where an unchanged target (mitcad#2810) or a surface body an Intersect
/// cannot use (mitcad#7493) is: its box, painted while the pointer is over
/// the message; nothing when the kernel gives none.
fn target_place<K: Kernel>(kernel: &K, target: &K::Shape) -> Vec<crate::notice::NoticePlace> {
    match kernel.bounding_box(target) {
        Ok(Some(b)) => vec![crate::notice::NoticePlace::Box {
            min: b.min,
            max: b.max,
        }],
        _ => Vec::new(),
    }
}

// A cut across the components of an assembly and its walls in sheet metal
// (mitcad#3176).

/// A combine without a target body or a scope.
pub const NO_TARGET: &str = "no target body selected";
/// A scope on a join or an intersection.
pub const SCOPE_CUT_ONLY: &str =
    "only a cut takes its targets across the components of an assembly";
/// A scope beside a target body.
pub const SCOPE_AND_TARGET: &str = "a cut across the components of an assembly takes its targets from its scope, not a target body";
/// A scope with a new component.
pub const SCOPE_NEW_COMPONENT: &str = "a cut across the components of an assembly cuts them where they are, so it makes no new component";
/// Sheet walls on a join or an intersection.
pub const SHEET_WALLS_CUT_ONLY: &str = "only a cut chooses the walls it leaves in sheet metal";

// A cut of several picked target bodies (mitcad#3230).

/// A tool body among the Target Bodies.
pub const TARGET_IS_TOOL: &str = "a body cannot be both a target body and a tool body";

// A cut's clearance (mitcad#2928).

/// A clearance on a join or an intersection.
pub const CLEARANCE_CUT_ONLY: &str = "a clearance applies only when the operation is Cut";
/// A negative clearance.
pub const CLEARANCE_NEGATIVE: &str = "the clearance must not be negative";
/// A clearance with a tool that holds no solid.
pub const CLEARANCE_NO_SOLID: &str =
    "a clearance needs solid tool bodies: a surface body cannot be grown";

/// Copies of the tools grown by the clearance on every side, in the
/// combine's coordinates (each where it was picked). A tool without a solid
/// and one the kernel cannot grow fail the combine, the model as it was.
pub(crate) fn grown_tools<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    tools: &[K::Shape],
    clearance: f64,
) -> Result<Vec<K::Shape>, String> {
    tools
        .iter()
        .map(|tool| {
            if matches!(ctx.kernel.solid_count(tool), Ok(0)) {
                return Err(CLEARANCE_NO_SOLID.to_owned());
            }
            ctx.kernel
                .offset_solid(ctx.uid, tool, clearance)
                .map_err(|e| format!("a tool body cannot be grown by the clearance: {e}"))
        })
        .collect()
}

/// A tool of another component, moved into the combine's coordinates, and
/// what moved it there.
fn linked_tool<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    tool: &CombineTool,
    link: &OccurrenceLink,
) -> Result<(K::Shape, Transform), String> {
    let uid = tool.body;
    let (component, transform) = ctx.linked(link).map_err(|e| format!("tool {tool}: {e}"))?;
    let shape = ctx.body_in(component, uid)?;
    ctx.require_surfaces(uid, &shape)?;
    let placed = ctx
        .kernel
        .transform_shape(&shape, &transform, None)
        .map_err(|e| format!("tool {tool}: {e}"))?;
    Ok((placed, transform))
}
