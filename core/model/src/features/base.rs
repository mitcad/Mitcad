// SPDX-License-Identifier: MIT
//! Base feature: bodies without history, stored as
//! B-rep data in the project. Imported files (STEP, IGES, BRep, STL, OBJ)
//! and the bodies of .f3d files become base features, and the .f3d
//! importer replays a feature it cannot rebuild as one (the fallback).
//!
//! The bodies become new bodies (`<feature>.b<i>` for body i), or join, cut
//! or intersect participant bodies like an extrusion's tool. Face j of the
//! feature is named `<feature>:import(<j>)`, counting the faces of the
//! bodies in order (body 0 first, each body's faces in the kernel's face
//! order), so the names stay the same as long as the data does.
//!
//! The data is OCCT's binary B-rep format, kept in memory as it is and
//! written to single-file designs and commands zlib-compressed and
//! base64-encoded, or to the store of a project (version 3, P12a) and
//! referred to by its SHA-256 (see [`Brep`]).

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::effects::names_participants;
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    Operation, References, is_false,
};
use crate::ids::BodyUid;
use crate::kernel::{BooleanOp, BooleanPiece, Kernel};
use crate::parameters::ParamId;
use crate::sha256::Sha256;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaseDef<P = ParamId> {
    pub bodies: Vec<BaseBody>,
    /// New bodies by default; join, cut and intersect work on the
    /// participants, as an extrusion's operation does.
    #[serde(default = "new_body", skip_serializing_if = "is_new_body")]
    pub operation: Operation,
    /// The bodies a join, cut or intersect works on; empty for all bodies.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<BodyUid>,
    /// Where the bodies come from, e.g. the imported file's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// New bodies only: bodies these replace (the .f3d importer's
    /// fallback, T1). Body i takes the id and name of `replaces[i]`, so
    /// later features that use that body work on the new one; replaced
    /// bodies without a new one are removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<BodyUid>,
    /// Holds the own bodies of a component of a design linked with its
    /// components (mitcad#2209, `document/link_tree.rs`), or of the
    /// design's root: it may hold none, as the root of an assembly often
    /// has none of its own.
    #[serde(default, skip_serializing_if = "is_false")]
    pub linked_tree: bool,
    /// A base feature has no dimensions; the value form is unused.
    #[serde(skip)]
    pub values: PhantomData<P>,
}

fn new_body() -> Operation {
    Operation::NewBody
}

fn is_new_body(operation: &Operation) -> bool {
    *operation == Operation::NewBody
}

/// A body of a base feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaseBody {
    /// Its name in the source (a STEP part, an .f3d body); the new body
    /// is named after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Display colour, sRGB components in [0, 1].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[f64; 3]>,
    /// A mesh body (triangles without surfaces, from STL or OBJ): not a
    /// solid, so it can only be a new body.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mesh: bool,
    pub brep: Brep,
    /// Its number in the feature, its id `<feature>.b<number>`, kept when
    /// bodies before it were taken out (Find Repeated Parts, mitcad#1277);
    /// none: its place in the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// The number of its first face, `<feature>:import(<first_face>)`, kept
    /// likewise; none: the faces of the bodies before it counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_face: Option<u32>,
    /// The control cage its faces were made from, kept as data (an
    /// imported Form body, mitcad#1365; [`super::cage`]). Not part of the
    /// body's evaluation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cage: Option<Box<super::cage::ControlCage>>,
    /// A linked design's body (mitcad#1921): the material its source
    /// design gives it, by its id in this design, and the appearance
    /// likewise. The body takes them when the link is made and follows
    /// them when the link is read again, unless one was set on it by hand
    /// (`document/linked_looks.rs`). A record only: it does not change the
    /// body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<String>,
    /// A linked design's body (mitcad#2926): the appearances its source
    /// design gives its faces, by their ids in this design, each by the
    /// face's number (`<feature>:import(<number>)`). A face takes its
    /// appearance and follows it as the body does its own; a record only.
    /// Written as an object whose keys are the numbers as text.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        serialize_with = "face_numbers::serialize",
        deserialize_with = "face_numbers::deserialize"
    )]
    pub face_appearances: BTreeMap<u32, String>,
    /// A linked design's body (mitcad#7659): the grain direction its source
    /// design gives it, a unit vector in this body's coordinates. The body
    /// takes it and follows it as its appearance; a record only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain: Option<[f64; 3]>,
    /// The filament materials its source design gives some of those faces
    /// (mitcad#7687), by their ids in this design, recorded and followed
    /// likewise.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        serialize_with = "face_numbers::serialize",
        deserialize_with = "face_numbers::deserialize"
    )]
    pub face_materials: BTreeMap<u32, String>,
    /// A linked design's body (mitcad#3643): where it and its faces come
    /// from in the source design, so that the references to its faces
    /// follow them by their names there when the file is read again
    /// (`document/linked_faces.rs`). A record only: it does not change the
    /// body. None: a body of another base feature, a mesh body, or a link
    /// saved before it (recorded when its unchanged file is next read).
    /// Its key is one of the texts the reference renames pass over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<LinkedSource>,
    /// A linked design's body (mitcad#7196) that is only a reference there:
    /// the wing that a Wing Structure stands in the place of. It is one here
    /// too (`Document::is_reference_body`). A record only: it does not
    /// change the body. Not written for any other body, so a design saved
    /// before it has none.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reference: bool,
    /// The body of a structure that stands in a reference wing's place, or
    /// that wing (mitcad#7391): one text for the wing and its structure, by
    /// which Copy knows them together (`document/body_paste.rs`). It names
    /// nothing in this design. A record only, as `reference`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wing: Option<String>,
}

/// Where a linked design's body comes from (mitcad#3643, `BaseBody::source`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkedSource {
    /// The body in the source design: its id there, after the occurrences
    /// it is placed through when the design's bodies come in as one
    /// (`O3/O5/F2.b0`), so that two placements of one body are told apart.
    pub body: String,
    /// The names of each of its faces in the source design, sorted, in the
    /// body's face order: face `i` is `<feature>:import(<first face + i>)`
    /// here. Empty for a face without a name there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<Vec<String>>,
    /// The faces of this body (by their numbers here) proposed for
    /// references whose faces were not found when the link was last read:
    /// each at the same place in the face order of a body with as many
    /// faces, on a surface of the same type. Only a proposal, which the
    /// person confirms (Re-attach): the reference stays broken until then.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub proposed: std::collections::BTreeSet<u32>,
    /// The threads its source design gives it (mitcad#6575, mitcad#6703,
    /// `document/cosmetic_threads.rs`), in this body's coordinates: the
    /// `interference` query recognises mating threads by them. None: a link
    /// saved before them (recorded when its unchanged file is next read).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threads: Option<crate::document::LinkedThreads>,
    /// A body with an accepted overlap in its source design (mitcad#7242):
    /// from the coordinates it was made in there to this body's
    /// (`document/accepted_overlaps.rs`). None: a body without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_at: Option<crate::transform::Transform>,
}

// Its numbers are a design's, all finite.
impl Eq for LinkedSource {}

/// A map by face number as a JSON object (mitcad#2926): its keys are the
/// numbers as text, read back as numbers also where a feature is read
/// through buffered content (which does not take a text key for a
/// number), as the bodies of a paste are too (mitcad#7699,
/// `document/body_paste.rs`).
pub(crate) mod face_numbers {
    use std::collections::BTreeMap;

    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(crate) fn serialize<T: Serialize, S: Serializer>(
        map: &BTreeMap<u32, T>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_map(map.iter().map(|(face, value)| (face.to_string(), value)))
    }

    pub(crate) fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<u32, T>, D::Error> {
        BTreeMap::<String, T>::deserialize(deserializer)?
            .into_iter()
            .map(|(face, value)| {
                face.trim()
                    .parse::<u32>()
                    .map(|face| (face, value))
                    .map_err(|_| {
                        D::Error::custom("a face of a linked body is not given by its number")
                    })
            })
            .collect()
    }
}

impl<P> BaseDef<P> {
    pub const TYPE: &'static str = "base";
    pub const BASE_NAME: &'static str = "Base";

    pub fn new(bodies: Vec<BaseBody>) -> Self {
        Self {
            bodies,
            operation: Operation::NewBody,
            participants: Vec::new(),
            source: None,
            replaces: Vec::new(),
            linked_tree: false,
            values: PhantomData,
        }
    }

    map_params! {
        BaseDef {
            bodies: clone,
            operation: copy,
            participants: clone,
            source: clone,
            replaces: clone,
            linked_tree: copy,
            values: phantom,
        }
    }

    /// The definition without the geometry of its bodies (mitcad#8062):
    /// each body's B-rep data by its size alone, and no control cage;
    /// everything else as it is. The `feature` query's `brief` answer, which
    /// a card or tooltip about the feature reads instead of having the
    /// stored geometry of an import written out. Only to be written: its
    /// B-reps are those of [`Brep::without_data`].
    pub fn brief(&self) -> Self {
        let bodies = self
            .bodies
            .iter()
            .map(|body| BaseBody {
                name: body.name.clone(),
                color: body.color,
                mesh: body.mesh,
                brep: body.brep.without_data(),
                number: body.number,
                first_face: body.first_face,
                cage: None,
                material: body.material.clone(),
                appearance: body.appearance.clone(),
                face_appearances: body.face_appearances.clone(),
                grain: body.grain,
                face_materials: body.face_materials.clone(),
                source: body.source.clone(),
                reference: body.reference,
                wing: body.wing.clone(),
            })
            .collect();
        Self {
            bodies,
            operation: self.operation,
            participants: self.participants.clone(),
            source: self.source.clone(),
            replaces: self.replaces.clone(),
            linked_tree: self.linked_tree,
            values: PhantomData,
        }
    }

    /// Writes the definition to a fingerprint (P7d): what its serde form
    /// holds, with each body's B-rep data by the data's own fingerprint.
    /// A body's cage is left out: it does not change the body.
    pub(crate) fn fingerprint(&self, fingerprint: &mut crate::fingerprint::Fingerprint) {
        fingerprint.u64(self.bodies.len() as u64);
        for body in &self.bodies {
            fingerprint
                .option(body.name.as_deref(), |f, name| {
                    f.str(name);
                })
                .option(body.color, |f, color| {
                    for c in color {
                        f.f64(c);
                    }
                })
                .bool(body.mesh)
                .u128(body.brep.fingerprint())
                .option(body.number, |f, number| {
                    f.u64(u64::from(number));
                })
                .option(body.first_face, |f, face| {
                    f.u64(u64::from(face));
                });
        }
        let rest = (
            &self.operation,
            &self.participants,
            &self.source,
            &self.replaces,
        );
        serde_json::to_writer(&mut *fingerprint, &rest).expect("definitions serialize");
    }

    /// The id of new body `i`: the body it replaces, else
    /// `<feature>.b<number>` (its number, else `i`).
    #[doc(hidden)]
    pub fn body_uid(&self, feature: crate::ids::FeatureUid, i: u32) -> BodyUid {
        self.replaces.get(i as usize).copied().unwrap_or_else(|| {
            let number = self.bodies.get(i as usize).and_then(|b| b.number);
            BodyUid::new(feature, number.unwrap_or(i))
        })
    }

    /// The body whose id is `<feature>.b<number>` (mitcad#1277: its number
    /// is not always its place in the list). The numbers rise from body to
    /// body, so its place is its number or one a little before.
    pub fn body_numbered(&self, number: u32) -> Option<&BaseBody> {
        let number = number as usize;
        let places = self.bodies.len().min(number.saturating_add(1));
        self.bodies[..places]
            .iter()
            .enumerate()
            .rev()
            .map(|(i, body)| (body.number.map_or(i, |n| n as usize), body))
            .take_while(|(n, _)| *n >= number)
            .find(|(n, _)| *n == number)
            .map(|(_, body)| body)
    }
}

impl FeatureInfo for BaseDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for body in self.participants.iter().chain(&self.replaces) {
            references.body(*body);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        // Without bodies it only removes the bodies it replaces.
        // A linked design's component without bodies of its own
        // (mitcad#2209) holds none.
        if self.bodies.is_empty() && self.replaces.is_empty() && !self.linked_tree {
            return Err("a base feature needs at least one body".to_owned());
        }
        for (i, body) in self.bodies.iter().enumerate() {
            if body.name.as_ref().is_some_and(|n| n.trim().is_empty()) {
                return Err(format!("bodies[{i}]: the name is empty"));
            }
            if let Some(color) = body.color
                && !color.iter().all(|c| (0.0..=1.0).contains(c))
            {
                return Err(format!(
                    "bodies[{i}]: color components must be between 0 and 1, got {color:?}"
                ));
            }
            if let Some(cage) = &body.cage {
                cage.check()
                    .map_err(|e| format!("bodies[{i}]: its cage: {e}"))?;
            }
            if body.mesh && self.operation != Operation::NewBody {
                return Err(format!(
                    "bodies[{i}] is a mesh body, which can only be a new body"
                ));
            }
        }
        // Kept numbers (mitcad#1277): new bodies only, each after the one
        // before it.
        let numbered = self
            .bodies
            .iter()
            .any(|b| b.number.is_some() || b.first_face.is_some());
        if numbered && self.operation != Operation::NewBody {
            return Err("only new bodies keep their numbers".to_owned());
        }
        let mut last: Option<u32> = None;
        for (i, body) in (0u32..).zip(&self.bodies) {
            let number = body.number.unwrap_or(i);
            if last.is_some_and(|last| number <= last) {
                return Err(format!(
                    "bodies[{i}]: its number {number} does not follow the one before it"
                ));
            }
            last = Some(number);
        }
        if self.operation == Operation::NewBody && !self.participants.is_empty() {
            return Err("a new body base feature has no participant bodies".to_owned());
        }
        for (i, body) in self.participants.iter().enumerate() {
            if self.participants[..i].contains(body) {
                return Err(format!("body {body} is listed more than once"));
            }
            ctx.body(*body)?;
        }
        if !self.replaces.is_empty() && self.operation != Operation::NewBody {
            return Err("only new bodies can replace bodies".to_owned());
        }
        for (i, body) in self.replaces.iter().enumerate() {
            if self.replaces[..i].contains(body) {
                return Err(format!("body {body} is replaced more than once"));
            }
            ctx.body(*body)?;
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn new_component(&self) -> bool {
        self.operation == Operation::NewComponent
    }

    fn changed_bodies(&self) -> ChangedBodies {
        let joined = ChangedBodies::by_operation(self.operation, &self.participants);
        if self.replaces.is_empty() {
            joined.making_own_bodies()
        } else {
            joined.with(self.replaces.iter().copied())
        }
    }

    fn stored(&self) -> bool {
        true
    }

    fn names_its_bodies(&self) -> bool {
        names_participants(self.operation, &self.participants)
    }
}

impl<K: Kernel> Evaluate<K> for BaseDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let mut shapes = Vec::with_capacity(self.bodies.len());
        let mut first_face = 0;
        for (i, body) in self.bodies.iter().enumerate() {
            // A body whose bodies before it were taken out keeps its face
            // names (mitcad#1277).
            if let Some(kept) = body.first_face {
                if kept < first_face {
                    return Err(format!(
                        "body {i}: its first face {kept} is a face of a body before it"
                    ));
                }
                first_face = kept;
            }
            let data = body.brep.data().ok_or_else(|| {
                format!(
                    "body {i}: its B-rep data {} is missing from the project store ({})",
                    body.brep.sha256(),
                    crate::file::BREP_DIR
                )
            })?;
            // A body being added from a shape adopts that shape: the body
            // its data reads as, without writing and reading the B-rep
            // (mitcad#244); otherwise, or where the kernel cannot, the
            // data is read.
            let adopted = ctx
                .env
                .written_from
                .iter()
                .find(|(brep, _)| brep.is(&body.brep))
                .and_then(|(_, shape)| ctx.kernel.adopt_shape(ctx.uid, shape, first_face).ok());
            let (shape, faces) = match adopted {
                Some(adopted) => adopted,
                None => ctx
                    .kernel
                    .import_brep(ctx.uid, data, first_face)
                    .map_err(|e| format!("body {i}: {e}"))?,
            };
            first_face += faces;
            shapes.push(shape);
        }
        let mut output = FeatureOutput::default();
        let op = match self.operation {
            Operation::NewBody
            | Operation::NewComponent
            | Operation::NewBodies
            | Operation::NewComponents => {
                let count = shapes.len();
                for (i, shape) in (0..).zip(shapes) {
                    output
                        .changes
                        .push(BodyChange::Set(self.body_uid(ctx.uid, i), shape));
                }
                for replaced in self.replaces.iter().skip(count) {
                    // Read it, so the cache key holds the body it removes.
                    ctx.body(*replaced)?;
                    output.changes.push(BodyChange::Remove(*replaced));
                }
                return Ok(output);
            }
            Operation::Join => BooleanOp::Join,
            Operation::Cut => BooleanOp::Cut,
            Operation::Intersect => BooleanOp::Intersect,
        };
        let tool = if shapes.len() == 1 {
            shapes.remove(0)
        } else {
            ctx.kernel.compound(&shapes).map_err(|e| e.to_string())?
        };
        output.tool = Some(tool.clone());
        // Mesh bodies are left out of all bodies and refused when listed
        // (mitcad#399).
        let participants = if self.participants.is_empty() {
            ctx.surface_bodies()
        } else {
            self.participants
                .iter()
                .map(|uid| ctx.surface_body(*uid).map(|shape| (*uid, shape)))
                .collect::<Result<_, _>>()?
        };
        output.changes = apply_tool(ctx, op, &participants, &tool, "base feature")?;
        Ok(output)
    }
}
/// A cut piece holding less than this part of the volume of the largest
/// piece of its body is a lump of that body, not a body of its own.
const NEGLIGIBLE: f64 = 1e-6;

/// The failure of a join whose tool touches none of its participants.
pub(crate) fn touches_none(what: &str) -> String {
    format!("the {what} does not touch any participant body")
}

/// The body changes of a join, cut or intersect of a tool with participant
/// bodies, as an extrusion makes them: joined bodies merge into the first
/// participant they touch (with every solid of theirs, [`join_pieces`])
/// and tool solids that merge with none become new bodies, with a warning
/// ([`warn_stray`]); a cut or
/// intersection keeps each body for its first piece, makes new bodies of
/// the other pieces and removes a body it leaves nothing of.
/// `what` names the tool in errors ("the base feature does not touch ...").
pub(crate) fn apply_tool<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    op: BooleanOp,
    participants: &[(BodyUid, K::Shape)],
    tool: &K::Shape,
    what: &str,
) -> Result<Vec<BodyChange<K::Shape>>, String> {
    let verb = match op {
        BooleanOp::Join => "join",
        BooleanOp::Cut => "cut",
        BooleanOp::Intersect => "intersect",
    };
    if participants.is_empty() {
        // A component without bodies of its own whose child occurrence's
        // body the tool touches says so (mitcad#958).
        if op == BooleanOp::Join
            && let Some((own, rest)) = super::join_elsewhere::joined_elsewhere(ctx, tool)
        {
            return Err(format!("there is no body of {own} to join{rest}"));
        }
        return Err(format!("there is no body to {verb}"));
    }
    // A join, cut or intersection works on each lump of a body of several
    // (its disjoint solids, as a combine of bodies apart makes it), so that
    // the body keeps its lumps and only a lump the tool splits gives new
    // bodies (mitcad#658); a join keeps the lumps it does not reach
    // (mitcad#1003).
    let lumps: Vec<Vec<K::Shape>> = participants
        .iter()
        .map(|(_, s)| body_lumps(ctx.kernel, s))
        .collect();
    let targets: Vec<&K::Shape> = lumps.iter().flatten().collect();
    let result = ctx.boolean(op, &targets, tool).map_err(|e| e.to_string())?;
    if !result.touched.iter().any(|t| *t) {
        return Err(match op {
            // What it touches instead in the component's child
            // occurrences, which a feature cannot join into (mitcad#958).
            BooleanOp::Join => match super::join_elsewhere::joined_elsewhere(ctx, tool) {
                Some((own, rest)) => {
                    format!("the {what} does not touch any participant body of {own}{rest}")
                }
                None => touches_none(what),
            },
            BooleanOp::Cut => format!("the {what} does not cut into any participant body"),
            BooleanOp::Intersect => format!("the {what} does not intersect any participant body"),
        });
    }
    let mut changes = Vec::new();
    match op {
        BooleanOp::Join => {
            for joined in join_pieces(ctx.kernel, result.pieces, &lumps, &result.touched) {
                match joined {
                    Joined::Body(i, shape) => {
                        changes.push(BodyChange::Set(participants[i].0, shape));
                    }
                    Joined::Merged(i) => changes.push(BodyChange::Remove(participants[i].0)),
                    Joined::Stray(shape) => {
                        warn_stray(ctx, &shape);
                        changes.push(BodyChange::Set(ctx.new_body(), shape));
                    }
                    Joined::Apart(shape) => {
                        changes.push(BodyChange::Set(ctx.new_body(), shape));
                    }
                }
            }
        }
        BooleanOp::Cut | BooleanOp::Intersect => {
            // The pieces of each lump (target).
            let mut pieces: Vec<Vec<K::Shape>> = vec![Vec::new(); targets.len()];
            for piece in result.pieces {
                if let Some(source) = piece.sources.first() {
                    pieces[*source].push(piece.shape);
                }
            }
            let mut first = 0;
            for (i, (uid, _)) in participants.iter().enumerate() {
                let range = first..first + lumps[i].len();
                first = range.end;
                if !range.clone().any(|k| result.touched[k]) {
                    continue;
                }
                let own = if lumps[i].len() == 1 {
                    lump_needles(ctx.kernel, std::mem::take(&mut pieces[range.start]))
                } else {
                    // Each lump's first piece stays in the body, with the
                    // lumps a cut does not reach (an intersection leaves
                    // nothing of those); a lump's other pieces are new
                    // bodies, as a body of one solid's.
                    let mut kept = Vec::new();
                    let mut others = Vec::new();
                    let start = range.start;
                    for k in range {
                        if !result.touched[k] {
                            if op == BooleanOp::Cut {
                                kept.push(lumps[i][k - start].clone());
                            }
                            continue;
                        }
                        let mut each =
                            lump_needles(ctx.kernel, std::mem::take(&mut pieces[k])).into_iter();
                        kept.extend(each.next());
                        others.extend(each);
                    }
                    let mut own = Vec::new();
                    match kept.len() {
                        0 => {}
                        1 => own.extend(kept),
                        _ => match ctx.kernel.compound(&kept) {
                            Ok(body) => own.push(body),
                            // (Without compounds, each lump a body.)
                            Err(_) => own.extend(kept),
                        },
                    }
                    own.extend(others);
                    own
                };
                // The pieces' ids (mitcad#408); none left for the body
                // removes it.
                let named = ctx.piece_ids(*uid, own);
                if !named.iter().any(|(id, _)| id == uid) {
                    changes.push(BodyChange::Remove(*uid));
                }
                for (id, piece) in named {
                    changes.push(BodyChange::Set(id, piece));
                }
            }
        }
    }
    Ok(changes)
}

/// The warning of a join whose tool solid merges with no body
/// (mitcad#2127): one that touches a body only along an edge or at a
/// point (two solids that share no face cannot be one solid), or a
/// profile of several that lies away from the bodies, which the join
/// makes a body of its own.
pub(crate) const JOINED_APART: &str = "a part of the joined shape touches the bodies at most along \
     an edge or at a point, so it became a body of its own";

/// Warns that a join made `stray`, a tool solid that merges with no body,
/// a body of its own ([`JOINED_APART`]); its box is the warning's place.
pub(crate) fn warn_stray<K: Kernel>(ctx: &mut EvalContext<'_, K>, stray: &K::Shape) {
    let places = match ctx.kernel.bounding_box(stray) {
        Ok(Some(b)) => vec![crate::notice::NoticePlace::Box {
            min: b.min,
            max: b.max,
        }],
        _ => Vec::new(),
    };
    ctx.warn_at(JOINED_APART, places);
}

/// What a join makes of one participant body ([`join_pieces`]).
pub(crate) enum Joined<S> {
    /// Participant i's new shape: the pieces of it and of the participants
    /// merged into it, with the lumps of theirs the tool does not reach;
    /// several solids in one compound.
    Body(usize, S),
    /// Participant i, merged into another.
    Merged(usize),
    /// A tool solid that touches no participant.
    Stray(S),
    /// A solid of a participant's that the kernel could not put in one
    /// compound with the others (a kernel without compounds): a body of
    /// its own rather than dropped.
    Apart(S),
}

/// The bodies a join of a tool with the lumps of participant bodies makes
/// ([`body_lumps`]; `lumps[i]` participant i's, the boolean's targets in
/// that order, `touched` by target), in the order of the pieces. A piece
/// goes to the participant of its first source; the participants a piece
/// merges go into the first of them, with all their pieces; each keeps the
/// lumps the tool does not reach, and a participant left with several
/// solids holds them in one compound. No solid of a participant is
/// dropped: before, a participant's pieces were set one after another and
/// the last one won (mitcad#1003).
pub(crate) fn join_pieces<K: Kernel>(
    kernel: &K,
    pieces: Vec<BooleanPiece<K::Shape>>,
    lumps: &[Vec<K::Shape>],
    touched: &[bool],
) -> Vec<Joined<K::Shape>> {
    // The participant of each target (lump).
    let owner: Vec<usize> = lumps
        .iter()
        .enumerate()
        .flat_map(|(i, l)| std::iter::repeat_n(i, l.len()))
        .collect();
    // Each participant's root: the first participant of the ones the
    // pieces merge it with.
    fn root(roots: &[usize], mut i: usize) -> usize {
        while roots[i] != i {
            i = roots[i];
        }
        i
    }
    let mut roots: Vec<usize> = (0..lumps.len()).collect();
    for piece in &pieces {
        if let Some((first, merged)) = piece.sources.split_first() {
            for other in merged {
                let a = root(&roots, owner[*first]);
                let b = root(&roots, owner[*other]);
                roots[a.max(b)] = a.min(b);
            }
        }
    }
    let roots: Vec<usize> = (0..lumps.len()).map(|i| root(&roots, i)).collect();
    // The solids of each root, and what to give back in the pieces' order.
    enum Slot<S> {
        Body(usize),
        Merged(usize),
        Stray(S),
    }
    let mut groups: Vec<(usize, Vec<K::Shape>)> = Vec::new();
    let mut slots: Vec<Slot<K::Shape>> = Vec::new();
    let mut merged = vec![false; lumps.len()];
    for piece in pieces {
        let Some(first) = piece.sources.first() else {
            slots.push(Slot::Stray(piece.shape));
            continue;
        };
        let to = roots[owner[*first]];
        match groups.iter().position(|(r, _)| *r == to) {
            Some(k) => groups[k].1.push(piece.shape),
            None => {
                slots.push(Slot::Body(groups.len()));
                groups.push((to, vec![piece.shape]));
            }
        }
        for source in &piece.sources {
            let i = owner[*source];
            if roots[i] != i && !merged[i] {
                merged[i] = true;
                slots.push(Slot::Merged(i));
            }
        }
    }
    // The lumps the tool does not reach stay with their participant's
    // root (a participant the join does not reach at all is unchanged).
    let reached: Vec<bool> = (0..lumps.len())
        .map(|i| owner.iter().zip(touched).any(|(o, t)| *o == i && *t))
        .collect();
    for (k, lump) in lumps.iter().flatten().enumerate() {
        let i = owner[k];
        if reached[i]
            && touched.get(k) != Some(&true)
            && let Some(group) = groups.iter_mut().find(|(r, _)| *r == roots[i])
        {
            group.1.push(lump.clone());
        }
    }
    let mut joined = Vec::new();
    for slot in slots {
        match slot {
            Slot::Stray(shape) => joined.push(Joined::Stray(shape)),
            Slot::Merged(i) => joined.push(Joined::Merged(i)),
            Slot::Body(k) => {
                let to = groups[k].0;
                let solids = std::mem::take(&mut groups[k].1);
                if solids.len() == 1 {
                    joined.extend(solids.into_iter().map(|s| Joined::Body(to, s)));
                } else if let Ok(body) = kernel.compound(&solids) {
                    joined.push(Joined::Body(to, body));
                } else {
                    let mut each = solids.into_iter();
                    joined.extend(each.next().map(|s| Joined::Body(to, s)));
                    joined.extend(each.map(Joined::Apart));
                }
            }
        }
    }
    joined
}

/// The lumps of a body for a boolean: its solids where it has several and
/// they hold all of its faces, else the body (one solid, or sheet faces
/// beside its solids).
pub(crate) fn body_lumps<K: Kernel>(kernel: &K, shape: &K::Shape) -> Vec<K::Shape> {
    // (Without making a shape of a large body's one solid, where the
    // kernel counts them.)
    if kernel.solid_count(shape).is_ok_and(|n| n < 2) {
        return vec![shape.clone()];
    }
    let solids = kernel.solids(shape).unwrap_or_default();
    let faces = |s: &K::Shape| kernel.face_count(s).ok();
    if solids.len() > 1
        && solids.iter().map(faces).sum::<Option<usize>>() == faces(shape)
        && faces(shape).is_some()
    {
        solids
    } else {
        vec![shape.clone()]
    }
}

/// The pieces a cut left of one body. Pieces of negligible volume (needles
/// left where the tool's wall lies almost on a wall of the body) stay in
/// the body as lumps beside its first real piece, as the file keeps them;
/// they are no bodies of their own.
pub(crate) fn lump_needles<K: Kernel>(kernel: &K, mut own: Vec<K::Shape>) -> Vec<K::Shape> {
    if own.len() < 2 {
        return own;
    }
    let volumes: Vec<f64> = own
        .iter()
        .map(|s| {
            kernel
                .mass_properties(s)
                .map_or(f64::NAN, |m| m.volume.abs())
        })
        .collect();
    let largest = volumes
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(0.0, f64::max);
    let tiny: Vec<bool> = volumes.iter().map(|v| *v < NEGLIGIBLE * largest).collect();
    if let Some(head) = tiny.iter().position(|t| !t)
        && tiny.iter().any(|t| *t)
    {
        let group: Vec<K::Shape> = (0..own.len())
            .filter(|k| *k == head || tiny[*k])
            .map(|k| own[k].clone())
            .collect();
        if let Ok(joined) = kernel.compound(&group) {
            let mut kept: Vec<K::Shape> = Vec::new();
            for (k, piece) in own.drain(..).enumerate() {
                if k == head {
                    kept.push(joined.clone());
                } else if !tiny[k] {
                    kept.push(piece);
                }
            }
            own = kept;
        }
    }
    own
}

/// B-rep data of a body: OCCT's binary format (or its text format), as the
/// kernel writes and reads it ([`Kernel::brep_data`],
/// [`Kernel::import_brep`]). Cloning shares the data.
///
/// In single-file designs (version 2) and commands it is an object with
/// the zlib-compressed data in base64 and its size:
///
/// ```json
/// {"format": "occt", "compression": "zlib", "size": 6146, "data": "eJy1V..."}
/// ```
///
/// `compression` may also be `"none"`. The encoded form is computed once
/// and kept, so saving a design again does not compress again.
///
/// A design file of version 3 (P12a, [`crate::file::project`]) refers to
/// the data in its project's store by the SHA-256 of the uncompressed data;
/// the store's file holds it zlib-compressed:
///
/// ```json
/// {"format": "occt", "compression": "zlib", "size": 6146, "sha256": "3fa9...e1"}
/// ```
///
/// Read, such a B-rep is a *reference* without its data until the store
/// gives it ([`Brep::resolve`]); one whose data the store does not have
/// stays a reference, and its base feature fails to evaluate.
#[derive(Clone)]
pub struct Brep(Arc<BrepData>);

#[doc(hidden)]
pub struct BrepData {
    /// None for a reference, and for a brief definition's B-rep
    /// (`Brep::without_data`).
    bytes: Option<Vec<u8>>,
    size: u64,
    /// Of the data; known from the start for a reference.
    sha256: OnceLock<Sha256>,
    encoded: OnceLock<String>,
    /// Of `bytes`, for the definition's fingerprint (P7d).
    fingerprint: OnceLock<u128>,
}

/// Largest B-rep accepted from a file, so a corrupt or hostile size cannot
/// exhaust memory: 512 MiB, far above a real body's OCCT data (mitcad#928).
pub const MAX_SIZE: u64 = 512 << 20;

/// Most B-rep data one design file may decode in all, so that a file of
/// many bodies cannot ask for many times [`MAX_SIZE`] (mitcad#928).
pub const MAX_FILE_SIZE: u64 = 2 << 30;

/// The most decoded bytes accepted per zlib-compressed byte, checked
/// before inflating: real OCCT data compresses a few times, zlib itself
/// reaches about 1032 (mitcad#928).
const MAX_RATIO: u64 = 64;

/// What any zlib data may decode to whatever its compressed size, so that
/// small data is never refused by [`MAX_RATIO`].
const RATIO_ALLOWANCE: u64 = 1 << 20;

/// The most bytes that `compressed` bytes of zlib data are accepted to
/// decode to (`MAX_RATIO` times them and an allowance): a larger declared
/// or decoded size is refused, so a small file cannot fill memory with a
/// zlib bomb (mitcad#928). The library sources' designs in a project's
/// store use it too.
pub fn max_inflated(compressed: usize) -> u64 {
    MAX_RATIO
        .saturating_mul(compressed as u64)
        .saturating_add(RATIO_ALLOWANCE)
}

std::thread_local! {
    /// The B-rep budget of the design file being read on this thread:
    /// the bytes left and the file's limit; None outside a file's reading.
    static FILE_BUDGET: Cell<Option<(u64, u64)>> = const { Cell::new(None) };
}

/// While it lives, the B-rep data decoded on this thread counts against
/// one design file's budget ([`MAX_FILE_SIZE`]); reading another file
/// inside it starts a budget of its own, and the outer one's is back when
/// that ends (mitcad#928).
pub(crate) struct FileBudget {
    outer: Option<(u64, u64)>,
}

impl FileBudget {
    /// A design file's budget of [`MAX_FILE_SIZE`] bytes.
    pub(crate) fn start() -> Self {
        Self::with_limit(MAX_FILE_SIZE)
    }

    /// A budget of `limit` bytes (tests use small ones).
    pub(crate) fn with_limit(limit: u64) -> Self {
        Self {
            outer: FILE_BUDGET.replace(Some((limit, limit))),
        }
    }
}

impl Drop for FileBudget {
    fn drop(&mut self) {
        FILE_BUDGET.set(self.outer);
    }
}

/// Takes `size` bytes from the budget of the file being read, if one is;
/// an error when the file's B-rep data would exceed it.
fn take_from_budget(size: u64) -> Result<(), String> {
    match FILE_BUDGET.get() {
        Some((left, limit)) if size > left => Err(format!(
            "the design's B-rep data exceeds {limit} bytes in all"
        )),
        Some((left, limit)) => {
            FILE_BUDGET.set(Some((left - size, limit)));
            Ok(())
        }
        None => Ok(()),
    }
}

/// Why `size` decoded bytes are refused for `compressed` bytes of zlib
/// data before inflating them, if they are.
fn check_inflated_size(size: u64, compressed: usize) -> Result<(), String> {
    if size > MAX_SIZE {
        return Err(format!("{size} bytes, more than {MAX_SIZE}"));
    }
    if size > max_inflated(compressed) {
        return Err(format!(
            "{size} bytes from {compressed} compressed bytes, more than {MAX_RATIO} times \
             them"
        ));
    }
    Ok(())
}

/// The compression level of the stored forms.
const LEVEL: u8 = 6;

impl Brep {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(Arc::new(BrepData {
            size: bytes.len() as u64,
            bytes: Some(bytes),
            sha256: OnceLock::new(),
            encoded: OnceLock::new(),
            fingerprint: OnceLock::new(),
        }))
    }

    /// A reference to `size` bytes of data whose SHA-256 is `sha256`, kept
    /// elsewhere (a project's store).
    pub fn reference(sha256: Sha256, size: u64) -> Self {
        Self(Arc::new(BrepData {
            bytes: None,
            size,
            sha256: OnceLock::from(sha256),
            encoded: OnceLock::new(),
            fingerprint: OnceLock::new(),
        }))
    }

    /// The data; None for a reference.
    pub fn data(&self) -> Option<&[u8]> {
        self.0.bytes.as_deref()
    }

    /// Whether `other` is this very data (a clone of it), not only equal
    /// data.
    pub(crate) fn is(&self, other: &Brep) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Whether this is a reference without its data.
    pub fn is_reference(&self) -> bool {
        self.0.bytes.is_none()
    }

    /// The size of the data in bytes.
    pub fn size(&self) -> u64 {
        self.0.size
    }

    /// The SHA-256 of the data, worked out once.
    pub fn sha256(&self) -> Sha256 {
        *self
            .0
            .sha256
            .get_or_init(|| Sha256::of(self.data().expect("a reference is made with its SHA-256")))
    }

    /// A reference to this data, as a version 3 design file writes it.
    pub fn to_reference(&self) -> Brep {
        if self.is_reference() {
            self.clone()
        } else {
            Brep::reference(self.sha256(), self.size())
        }
    }

    /// This B-rep's size without its data, for [`BaseDef::brief`]: written,
    /// it has neither `data` nor `sha256`, which would first have to be
    /// worked out of all the data; read back it is refused. It is only to be
    /// written: [`Brep::sha256`] and what needs it (comparing, a
    /// fingerprint) panic. A reference has no data to leave out and stays
    /// one.
    pub(crate) fn without_data(&self) -> Brep {
        if self.is_reference() {
            return self.clone();
        }
        Self(Arc::new(BrepData {
            bytes: None,
            size: self.size(),
            sha256: OnceLock::new(),
            encoded: OnceLock::new(),
            fingerprint: OnceLock::new(),
        }))
    }

    /// The data zlib-compressed, the content of its file in a project's
    /// store; None for a reference.
    pub fn stored(&self) -> Option<Vec<u8>> {
        let data = self.data()?;
        // Read from a single file: its compressed data is at hand.
        if let Some(encoded) = self.0.encoded.get()
            && let Ok(compressed) = crate::base64::decode(encoded)
        {
            return Some(compressed);
        }
        Some(miniz_oxide::deflate::compress_to_vec_zlib(data, LEVEL))
    }

    /// The data of this reference from the content of its store file,
    /// checked against the reference's size and SHA-256.
    ///
    /// A size above [`MAX_SIZE`] or above [`max_inflated`] of the store
    /// file is refused before inflating (mitcad#928).
    pub fn resolve(&self, stored: &[u8]) -> Result<Brep, String> {
        check_inflated_size(self.size(), stored.len())
            .map_err(|e| format!("its declared size is {e}"))?;
        let size = usize::try_from(self.size()).map_err(|_| "too large".to_owned())?;
        let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(stored, size)
            .map_err(|e| format!("it does not decompress: {:?}", e.status))?;
        if bytes.len() != size {
            return Err(format!("it has {} bytes, expected {size}", bytes.len()));
        }
        let sha256 = Sha256::of(&bytes);
        if sha256 != self.sha256() {
            return Err(format!("its data has the SHA-256 {sha256}"));
        }
        let brep = Brep::new(bytes);
        let _ = brep.0.sha256.set(sha256);
        Ok(brep)
    }

    /// Checks a store file against its content id without keeping its decoded data.
    /// The model's usual decoded-size limit also applies to version recording.
    pub fn check_stored(sha256: &Sha256, mut stored: &[u8]) -> Result<(), String> {
        use miniz_oxide::{DataFormat, MZFlush, MZStatus, inflate::stream};
        let mut state = stream::InflateState::new_boxed(DataFormat::Zlib);
        let mut output = [0u8; 64 * 1024];
        let mut hasher = crate::sha256::Hasher::new();
        let mut size = 0u64;
        loop {
            let result = stream::inflate(&mut state, stored, &mut output, MZFlush::None);
            stored = &stored[result.bytes_consumed..];
            size += result.bytes_written as u64;
            if size > MAX_SIZE {
                return Err(format!("its decoded data exceeds {MAX_SIZE} bytes"));
            }
            hasher.update(&output[..result.bytes_written]);
            match result.status {
                Ok(MZStatus::StreamEnd) => break,
                Ok(MZStatus::Ok) if result.bytes_consumed > 0 || result.bytes_written > 0 => {}
                _ => return Err("it does not decompress as complete zlib data".to_owned()),
            }
        }
        if !stored.is_empty() {
            return Err("it has extra bytes after its zlib data".to_owned());
        }
        let actual = hasher.finish();
        if actual != *sha256 {
            return Err(format!("its data has the SHA-256 {actual}"));
        }
        Ok(())
    }

    /// The fingerprint of the data, worked out once.
    pub(crate) fn fingerprint(&self) -> u128 {
        *self.0.fingerprint.get_or_init(|| match self.data() {
            Some(bytes) => crate::fingerprint::of_bytes("brep", bytes),
            None => crate::fingerprint::of_bytes("brep reference", &self.sha256().0),
        })
    }

    fn encoded(&self, data: &[u8]) -> &str {
        self.0.encoded.get_or_init(|| {
            crate::base64::encode(&miniz_oxide::deflate::compress_to_vec_zlib(data, LEVEL))
        })
    }
}

impl PartialEq for Brep {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        match (self.data(), other.data()) {
            (Some(a), Some(b)) => a == b,
            // The same data, here or referred to.
            _ => self.size() == other.size() && self.sha256() == other.sha256(),
        }
    }
}

impl fmt::Debug for Brep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_reference() {
            write!(
                f,
                "Brep({} bytes, reference {})",
                self.size(),
                self.sha256()
            )
        } else {
            write!(f, "Brep({} bytes)", self.size())
        }
    }
}

impl Serialize for Brep {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct BrepFile<'a> {
            format: &'a str,
            compression: &'a str,
            size: u64,
            #[serde(skip_serializing_if = "Option::is_none")]
            data: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            sha256: Option<String>,
        }
        let (data, sha256) = match self.data() {
            Some(data) => (Some(self.encoded(data)), None),
            // Neither for one without its data (`Brep::without_data`).
            None => (None, self.0.sha256.get().map(ToString::to_string)),
        };
        BrepFile {
            format: "occt",
            compression: "zlib",
            size: self.size(),
            data,
            sha256,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Brep {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Owned {
            format: String,
            compression: String,
            size: u64,
            #[serde(default)]
            data: Option<String>,
            #[serde(default)]
            sha256: Option<String>,
        }
        let file = Owned::deserialize(deserializer)?;
        if file.format != "occt" {
            return Err(D::Error::custom(format!(
                "unknown B-rep format “{}” (expected \"occt\")",
                file.format
            )));
        }
        if file.size > MAX_SIZE {
            return Err(D::Error::custom(format!(
                "B-rep size {} is too large",
                file.size
            )));
        }
        let data = match (file.data, file.sha256) {
            (Some(data), None) => data,
            (None, Some(sha256)) => {
                // In a project's store (version 3).
                if file.compression != "zlib" {
                    return Err(D::Error::custom(format!(
                        "B-rep data in a project's store is zlib-compressed, not “{}”",
                        file.compression
                    )));
                }
                let sha256 = sha256
                    .parse()
                    .map_err(|e| D::Error::custom(format!("B-rep sha256: {e}")))?;
                return Ok(Brep::reference(sha256, file.size));
            }
            (Some(_), Some(_)) => {
                return Err(D::Error::custom(
                    "a B-rep has its \"data\" or a \"sha256\", not both",
                ));
            }
            (None, None) => return Err(D::Error::missing_field("data")),
        };
        let decoded = crate::base64::decode(&data)
            .map_err(|e| D::Error::custom(format!("B-rep data: {e}")))?;
        let size = file.size as usize;
        // Refused before inflating: a size its compressed data cannot
        // honestly have, or more than the file's budget (mitcad#928).
        if file.compression == "zlib" && file.size > max_inflated(decoded.len()) {
            return Err(D::Error::custom(format!(
                "B-rep size {} is too large for its {} compressed bytes (more than {MAX_RATIO} \
                 times them)",
                file.size,
                decoded.len()
            )));
        }
        take_from_budget(file.size).map_err(D::Error::custom)?;
        let (bytes, encoded) = match file.compression.as_str() {
            "zlib" => {
                let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&decoded, size)
                    .map_err(|e| {
                        D::Error::custom(format!("B-rep data does not decompress: {:?}", e.status))
                    })?;
                (bytes, Some(data))
            }
            "none" => (decoded, None),
            other => {
                return Err(D::Error::custom(format!(
                    "unknown B-rep compression “{other}” (expected \"zlib\" or \"none\")"
                )));
            }
        };
        if bytes.len() != size {
            return Err(D::Error::custom(format!(
                "B-rep data has {} bytes, expected {size}",
                bytes.len()
            )));
        }
        let brep = Brep::new(bytes);
        if let Some(encoded) = encoded {
            let _ = brep.0.encoded.set(encoded);
        }
        Ok(brep)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::features::FeatureDef;

    #[test]
    fn stored_content_checks_hash_and_complete_zlib_without_retaining_output() {
        for data in [Vec::new(), vec![b'a'; 150_000]] {
            let brep = Brep::new(data);
            let stored = brep.stored().unwrap();
            assert!(Brep::check_stored(&brep.sha256(), &stored).is_ok());
            assert!(
                Brep::check_stored(&Sha256::of(b"wrong"), &stored)
                    .unwrap_err()
                    .contains("SHA-256")
            );
            for end in [0, 1, stored.len() - 1] {
                assert!(
                    Brep::check_stored(&brep.sha256(), &stored[..end]).is_err(),
                    "{end}"
                );
            }
            let mut damaged = stored;
            let mut extra = damaged.clone();
            extra.extend_from_slice(b"unrelated bytes");
            assert!(
                Brep::check_stored(&brep.sha256(), &extra)
                    .unwrap_err()
                    .contains("extra bytes")
            );
            *damaged.last_mut().unwrap() ^= 1;
            assert!(Brep::check_stored(&brep.sha256(), &damaged).is_err());
        }
    }

    #[test]
    fn breps_round_trip_compressed() {
        let data: Vec<u8> = (0..2000u32).map(|i| (i % 7) as u8).collect();
        let brep = Brep::new(data.clone());
        let value = serde_json::to_value(&brep).unwrap();
        assert_eq!(value["format"], "occt");
        assert_eq!(value["compression"], "zlib");
        assert_eq!(value["size"], 2000);
        assert!(value["data"].as_str().unwrap().len() < 200, "{value}");
        let back: Brep = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(back.data(), Some(&data[..]));
        assert_eq!(back, brep);
        // Saving again writes the text it was read from.
        assert_eq!(serde_json::to_value(&back).unwrap(), value);
        assert_eq!(format!("{back:?}"), "Brep(2000 bytes)");

        let plain: Brep = serde_json::from_value(
            json!({"format": "occt", "compression": "none", "size": 3, "data": "Zm9v"}),
        )
        .unwrap();
        assert_eq!(plain.data(), Some(&b"foo"[..]));
    }

    #[test]
    fn references_name_the_data_by_its_sha256() {
        let data: Vec<u8> = (0..3000u32).map(|i| (i % 11) as u8).collect();
        let brep = Brep::new(data.clone());
        assert_eq!(brep.sha256(), Sha256::of(&data));
        let reference = brep.to_reference();
        assert!(reference.is_reference() && !brep.is_reference());
        assert_eq!(reference.data(), None);
        assert_eq!(reference, brep, "the same data, referred to");
        assert_eq!(
            format!("{reference:?}"),
            format!("Brep(3000 bytes, reference {})", brep.sha256())
        );
        let value = serde_json::to_value(&reference).unwrap();
        assert_eq!(
            value,
            json!({"format": "occt", "compression": "zlib", "size": 3000,
                   "sha256": brep.sha256().to_string()})
        );
        let back: Brep = serde_json::from_value(value).unwrap();
        assert!(back.is_reference());
        assert_eq!(back, brep);

        // The store's file: the data zlib-compressed, checked when read.
        let stored = brep.stored().unwrap();
        assert!(stored.len() < data.len());
        let resolved = back.resolve(&stored).unwrap();
        assert_eq!(resolved.data(), Some(&data[..]));
        let other = Brep::new(b"other data".to_vec()).stored().unwrap();
        assert!(
            back.resolve(&other)
                .unwrap_err()
                .contains("bytes, expected 3000")
        );
        let mut changed = data.clone();
        changed[7] ^= 1;
        let same_size = Brep::new(changed).stored().unwrap();
        assert!(back.resolve(&same_size).unwrap_err().contains("SHA-256"));
        assert!(
            back.resolve(b"not zlib")
                .unwrap_err()
                .contains("decompress")
        );

        // A file read from a single file keeps its compressed data at hand.
        let read: Brep = serde_json::from_value(serde_json::to_value(&brep).unwrap()).unwrap();
        assert_eq!(read.stored().unwrap(), stored);
    }

    #[test]
    fn malformed_references_are_rejected() {
        let sha = Sha256::of(b"x").to_string();
        let error = |value: serde_json::Value| {
            serde_json::from_value::<Brep>(value)
                .unwrap_err()
                .to_string()
        };
        assert!(
            error(json!({"format": "occt", "compression": "none", "size": 1, "sha256": sha}))
                .contains("zlib-compressed, not “none”")
        );
        assert!(
            error(json!({"format": "occt", "compression": "zlib", "size": 1, "sha256": "abc"}))
                .contains("not a SHA-256")
        );
        assert!(
            error(
                json!({"format": "occt", "compression": "zlib", "size": 1, "sha256": sha,
                         "data": "eA=="})
            )
            .contains("not both")
        );
        assert!(
            error(json!({"format": "occt", "compression": "zlib", "size": 1}))
                .contains("missing field `data`")
        );
    }

    #[test]
    fn malformed_breps_are_rejected() {
        let good = serde_json::to_value(Brep::new(b"some brep".to_vec())).unwrap();
        let with = |field: &str, value: serde_json::Value| {
            let mut v = good.clone();
            v[field] = value;
            serde_json::from_value::<Brep>(v).unwrap_err().to_string()
        };
        assert!(with("format", json!("step")).contains("unknown B-rep format “step”"));
        assert!(with("compression", json!("lzma")).contains("unknown B-rep compression"));
        assert!(with("size", json!(4)).contains("does not decompress"));
        assert!(with("size", json!(400)).contains("has 9 bytes, expected 400"));
        assert!(with("data", json!("Zm9v!")).contains("B-rep data:"));
        assert!(with("size", json!(1u64 << 40)).contains("too large"));
        let mut extra = good.clone();
        extra["file"] = json!("body.brep");
        assert!(
            serde_json::from_value::<Brep>(extra)
                .unwrap_err()
                .to_string()
                .contains("unknown field `file`")
        );
    }

    #[test]
    fn sizes_beyond_the_compressed_data_are_refused_before_inflating() {
        let good = serde_json::to_value(Brep::new(vec![b'x'; 5000])).unwrap();
        let compressed = crate::base64::decode(good["data"].as_str().unwrap())
            .unwrap()
            .len();
        let limit = max_inflated(compressed);
        assert_eq!(limit, 64 * compressed as u64 + (1 << 20));
        let mut large = good.clone();
        large["size"] = json!(limit + 1);
        let error = serde_json::from_value::<Brep>(large)
            .unwrap_err()
            .to_string();
        assert!(error.contains("is too large for its"), "{error}");
        // Up to the limit it is inflated, and then has the wrong size.
        let mut within = good.clone();
        within["size"] = json!(limit);
        let error = serde_json::from_value::<Brep>(within)
            .unwrap_err()
            .to_string();
        assert!(error.contains("expected"), "{error}");
        // Above the size limit whatever the data.
        let mut huge = good;
        huge["size"] = json!(1u64 << 32);
        let error = serde_json::from_value::<Brep>(huge)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("B-rep size 4294967296 is too large"),
            "{error}"
        );

        // A reference from the store, likewise.
        let brep = Brep::new(vec![b'x'; 5000]);
        let stored = brep.stored().unwrap();
        let declared = Brep::reference(brep.sha256(), max_inflated(stored.len()) + 1);
        let error = declared.resolve(&stored).unwrap_err();
        assert!(error.contains("its declared size is"), "{error}");
        assert!(error.contains("more than 64 times"), "{error}");
        let error = Brep::reference(brep.sha256(), MAX_SIZE + 1)
            .resolve(&stored)
            .unwrap_err();
        assert!(error.contains(&format!("more than {MAX_SIZE}")), "{error}");
        assert!(
            brep.to_reference()
                .resolve(&stored)
                .is_ok_and(|resolved| resolved == brep)
        );
    }

    #[test]
    fn a_file_s_budget_bounds_its_b_rep_data_in_all() {
        let brep = serde_json::to_value(Brep::new(vec![b'y'; 2000])).unwrap();
        let read = || serde_json::from_value::<Brep>(brep.clone()).map_err(|e| e.to_string());
        {
            let _budget = FileBudget::with_limit(5000);
            assert!(read().is_ok());
            assert!(read().is_ok());
            {
                // Another file read inside has a budget of its own.
                let _inner = FileBudget::with_limit(3000);
                assert!(read().is_ok());
                assert!(read().unwrap_err().contains("exceeds 3000 bytes in all"));
            }
            // The outer file's budget is back: 1000 bytes left.
            let error = read().unwrap_err();
            assert!(error.contains("exceeds 5000 bytes in all"), "{error}");
        }
        // Outside a file's reading, no budget.
        for _ in 0..4 {
            assert!(read().is_ok());
        }
    }

    #[test]
    fn linked_face_appearances_round_trip_by_face_number() {
        // mitcad#2926: the keys are numbers written as text, read back
        // through the tagged definition (buffered content) as numbers.
        let brep = serde_json::to_value(Brep::new(b"x".to_vec())).unwrap();
        let written = json!({
            "type": "base",
            "bodies": [{"brep": brep, "face_appearances": {"2": "blue", "13": "green"}}]
        });
        let def: FeatureDef<String> = serde_json::from_value(written.clone()).unwrap();
        let FeatureDef::Base(base) = &def else {
            panic!("a base feature");
        };
        assert_eq!(
            base.bodies[0].face_appearances,
            BTreeMap::from([(2, "blue".to_owned()), (13, "green".to_owned())])
        );
        assert_eq!(serde_json::to_value(&def).unwrap(), written);
        let text = serde_json::to_string(&def).unwrap();
        let again: FeatureDef<String> = serde_json::from_str(&text).unwrap();
        assert_eq!(again, def);
        // A key that is no face number is refused.
        let wrong = json!({
            "type": "base",
            "bodies": [{"brep": brep, "face_appearances": {"top": "blue"}}]
        });
        assert!(serde_json::from_value::<FeatureDef<String>>(wrong).is_err());
    }
}

#[cfg(test)]
mod needle_tests {
    use super::lump_needles;
    use crate::kernel::BoundingBox;
    use crate::testing::{MockKernel, MockShape};

    fn piece(history: &str, size: [f64; 3]) -> MockShape {
        MockShape {
            history: history.to_owned(),
            faces: Vec::new(),
            edges: Vec::new(),
            bounds: Some(BoundingBox {
                min: [0.0; 3],
                max: size,
            }),
            parts: Vec::new(),
            prisms: Vec::new(),
        }
    }

    #[test]
    fn needles_of_a_cut_stay_as_lumps_of_the_first_real_piece() {
        let kernel = MockKernel::default();
        kernel.measures.set(true);
        // Two real pieces and two needles of a millionth of a millionth.
        let pieces = vec![
            piece("needle0", [0.001, 0.001, 0.001]),
            piece("big", [10.0, 10.0, 10.0]),
            piece("other", [5.0, 5.0, 5.0]),
            piece("needle1", [0.001, 0.001, 0.001]),
        ];
        let kept = lump_needles(&kernel, pieces);
        assert_eq!(kept.len(), 2);
        // The first real piece holds the needles beside it.
        assert_eq!(kept[0].parts.len(), 3);
        assert!(
            kept[0].history.starts_with("compound("),
            "{}",
            kept[0].history
        );
        assert_eq!(kept[1].history, "other");
        // Without needles, and with one piece, nothing changes.
        let same = vec![piece("a", [10.0; 3]), piece("b", [9.0; 3])];
        assert_eq!(lump_needles(&kernel, same.clone()), same);
        let one = vec![piece("a", [1.0; 3])];
        assert_eq!(lump_needles(&kernel, one.clone()), one);
    }
}
