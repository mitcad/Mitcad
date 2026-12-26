// SPDX-License-Identifier: MIT
//! A pattern of identical copies built once (mitcad#2694): a rectangular,
//! circular or path pattern of features with fillets or chamfers among them
//! (a chamfered pocket or boss: a sketch, an extrude, a chamfer) copies
//! what the features did to the body instead of repeating them at every
//! element, and combines the copies with the body in one operation.
//!
//! What the features did is the material between the body before the
//! first of them and the body after the last ([`Kernel::feature_changes`]),
//! as the optimized compute option copies it (`face_copy.rs`): the material
//! they removed (the pocket with its chamfer) and the material they added
//! (the boss with its roundings); or, where they made a body (New Body),
//! that body. Each copy is that material moved to the element and named as
//! the copy-by-copy build names its faces ([`CopyNames`]): a face of a
//! copied feature `<pattern>:inst<element>(<face>)` (or by its cell,
//! [`crate::transform::Cell`]), a rounding's face `<pattern>:chamfer(<the
//! copy's edge>)`. Faces the features left in pieces (`#k`, mitcad#3751)
//! are numbered as the copy-by-copy build numbers them ([`CopyAt`]): piece
//! numbers a copied feature's tool has stay inside the copy's name, as the
//! moved tool has them; pieces the features' operations made are numbered
//! after the pattern's name, `<pattern>:inst<element>(<face>)#<k>` and
//! `<pattern>:fillet(<the copy's edge>)#<k>`, in the order the kernel
//! numbers the copy's pieces where the copy lies
//! ([`Kernel::piece_order`]; the body as the feature that made them left
//! it, moved to the element), which may differ from the original's order.
//! The removed copies are cut from the body, the added ones
//! joined to it, each in one boolean whose tool holds all the copies
//! ([`combine_copies`]: a compound of copies that stay apart, else their
//! union; a boolean that fails is tried again with each half of the copies,
//! down to single copies). The added copies are glued onto the body first
//! ([`glue_copies`], mitcad#3815): the added material is the features' own
//! faces closed by the part of the body's face they stand on (the kernel's
//! `feature_changes`), so each copy only touches the body there, and the
//! glued join keeps a rounding that leaves the body's face tangentially as
//! it is, where the exact join works that contact out again only to the
//! kernel's tolerance (an emboss's rounded foot on a revolved vase came
//! out 0.009 % smaller in area, and the result check refused it). Where
//! the glued join is not the union of the body and the copies, they are
//! joined as before. New bodies are the made body's copies, given ids in
//! the order the copy-by-copy build gives them.
//!
//! The result is kept only when it is the body the copy-by-copy build
//! gives, which holds where every copy has the same geometry relative to
//! its element (no copy cut differently by its surroundings):
//! - Adjust rebuilds each feature's tool at every element; every rebuilt
//!   tool must be the original's moved there (the same faces with the same
//!   areas, the same box): an extent up to the next face that reaches
//!   farther at one copy is not the same;
//! - every copy's faces are in the result, each face the features made
//!   with its copy's name and the original's area;
//! - the body has as many more faces, and as much more volume and area, as
//!   the elements times what the features changed (within a millionth of
//!   all the bodies' measures that sum adds up, each a whole body's
//!   integral): a copy whose seam lies on no face of the body, or partly
//!   off it, leaves faces of its own or misses some (a kernel that does
//!   not measure volumes and areas keeps the copy-by-copy build);
//! - no body is split, made or reached besides the one the features
//!   changed.
//!
//! Copies with values of their own (a pattern's stepped parameters, a table
//! pattern's rows) never come here: they are not identical (mitcad#6473).
//!
//! Otherwise the bodies are as before and the pattern repeats the features
//! one place after another as it did. Why it did is a line on standard
//! error with `MITCAD_BOOLEAN_TRACE` set (the feature's log), never a
//! message of the feature; the line also gives the seconds each stage took
//! (mitcad#2815: the checks of the features and their rebuilt tools, what
//! the features changed, the copies, the booleans, the check of the
//! result), so a slow build-once shows where its time went.
//! `MITCAD_NO_PATTERN_COPY_ONCE=1` turns the build-once off, for
//! comparisons.

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Instant;

use super::bodies::{BodySet, apply_tool_strays};
use super::dressup_copies::{CopyNames, input_shape};
use super::face_copy::separated;
use super::pattern::{
    ComputeOption, Element, Placed, REACH, adjust_rebuilt, is_scoped_cut, meet, moved_list,
    placed_copy, replay_tool,
};
use super::{EvalContext, FeatureDef, Operation};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{BoundingBox, FaceInfo, Kernel, KernelError, MassProperties};
use crate::recompute::Change;
use crate::topo::{EdgeName, FaceName, RoleKey, VertexName};

/// The features of a pattern at `places`, with the fillets and chamfers
/// among them (`dressups`) and every feature whose faces it copies
/// (`copied`), built once and copied to `elements` (see the module). False
/// when the pattern is to repeat them as before: the bodies and `ctx` are
/// then as they were.
pub(super) fn copy_once<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    places: &[Placed],
    elements: &[Element],
    compute: ComputeOption,
    copied: &BTreeSet<FeatureUid>,
    dressups: &BTreeSet<FeatureUid>,
) -> bool {
    if !enabled() || elements.is_empty() {
        return false;
    }
    let saved = (
        set.clone(),
        ctx.next_body,
        ctx.warnings.len(),
        ctx.pieces.clone(),
    );
    let mut stages = Stages::new();
    match attempt(
        ctx,
        set,
        places,
        elements,
        compute,
        copied,
        dressups,
        &mut stages,
    ) {
        Ok(()) => {
            trace(ctx, || {
                format!(
                    "{} copies built once and combined ({})",
                    elements.len(),
                    stages.text()
                )
            });
            true
        }
        Err(why) => {
            (*set, ctx.next_body, ctx.pieces) = (saved.0, saved.1, saved.3);
            ctx.warnings.truncate(saved.2);
            trace(ctx, || {
                format!("copies built one by one ({}): {why}", stages.text())
            });
            false
        }
    }
}

/// The seconds each stage of a build-once took, for its trace line
/// (mitcad#2815).
struct Stages {
    start: Instant,
    last: Instant,
    done: Vec<(&'static str, f64)>,
}

impl Stages {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            start: now,
            last: now,
            done: Vec::new(),
        }
    }

    /// The stage that ends now.
    fn mark(&mut self, stage: &'static str) {
        let now = Instant::now();
        self.done
            .push((stage, now.duration_since(self.last).as_secs_f64()));
        self.last = now;
    }

    /// `1.234 s: checks 0.100 s, changes 0.200 s, …`, the time after the
    /// last stage as `rest`.
    fn text(&self) -> String {
        let mut parts: Vec<String> = self
            .done
            .iter()
            .map(|(stage, seconds)| format!("{stage} {seconds:.3} s"))
            .collect();
        parts.push(format!("rest {:.3} s", self.last.elapsed().as_secs_f64()));
        format!(
            "{:.3} s: {}",
            self.start.elapsed().as_secs_f64(),
            parts.join(", ")
        )
    }
}

/// Off with `MITCAD_NO_PATTERN_COPY_ONCE=1`.
fn enabled() -> bool {
    std::env::var_os("MITCAD_NO_PATTERN_COPY_ONCE").is_none_or(|v| v.is_empty() || v == "0")
}

fn trace<K: Kernel>(ctx: &EvalContext<'_, K>, text: impl FnOnce() -> String) {
    if std::env::var_os("MITCAD_BOOLEAN_TRACE").is_some() {
        eprintln!("boolean-trace: pattern {} {}", ctx.uid, text());
    }
}

/// The body the features changed or made, as before and after them.
enum Touched<S> {
    /// An existing body: its shape before the first feature and after the
    /// last.
    Changed { body: BodyUid, before: S, after: S },
    /// A body the first feature made (New Body), as the last left it.
    Made { after: S },
}

#[allow(clippy::too_many_arguments)]
fn attempt<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    places: &[Placed],
    elements: &[Element],
    compute: ComputeOption,
    copied: &BTreeSet<FeatureUid>,
    dressups: &BTreeSet<FeatureUid>,
    stages: &mut Stages,
) -> Result<(), String> {
    if let Some(element) = elements.iter().find(|e| !e.transform.is_rigid()) {
        return Err(format!("element {} is no rigid motion", element.index));
    }
    if places.iter().any(|p| !p.steps.is_empty()) {
        return Err("patterns among the features".to_owned());
    }
    // The features in timeline order, each once, with no other feature
    // that changes bodies between them.
    let history = ctx.env.history;
    let mut seeds: Vec<(usize, FeatureUid)> = Vec::with_capacity(places.len());
    for place in places {
        let Some(at) = history.iter().position(|r| r.uid == place.feature) else {
            return Err(format!("{} has no result", place.feature));
        };
        if seeds.iter().any(|(_, f)| *f == place.feature) {
            return Err(format!("{} at two places", place.feature));
        }
        // (The read that recomputes the pattern when the feature changes.)
        ctx.feature_changed_bodies(place.feature)?;
        seeds.push((at, place.feature));
    }
    seeds.sort_unstable();
    let positions: Vec<usize> = seeds.iter().map(|(at, _)| *at).collect();
    if positions
        .windows(2)
        .any(|w| separated(history, &positions, w[0], w[1]))
    {
        return Err("another feature changes bodies between them".to_owned());
    }

    // The one body the features changed or made.
    let mut bodies: Vec<BodyUid> = Vec::new();
    for at in &positions {
        let Some(output) = &history[*at].output else {
            return Err(format!("{} has no output", history[*at].uid));
        };
        for change in &output.changes {
            match change {
                Change::Set(body, _) if !bodies.contains(body) => bodies.push(*body),
                Change::Set(..) => {}
                Change::Remove(body) => return Err(format!("the features remove {body}")),
            }
        }
    }
    let [body] = bodies[..] else {
        return Err(format!("the features change {} bodies", bodies.len()));
    };
    let first = positions
        .iter()
        .find(|at| history[**at].shape_set(body).is_some())
        .expect("a feature sets the body");
    let last = positions
        .iter()
        .rev()
        .find(|at| history[**at].shape_set(body).is_some())
        .expect("a feature sets the body");
    let after = history[*last]
        .shape_set(body)
        .cloned()
        .expect("the body set");
    // The result is checked by its volume and area: a kernel that does not
    // measure them keeps the copy-by-copy build.
    if measure(ctx.kernel, &after).is_none() {
        return Err("the kernel does not measure the bodies".to_owned());
    }

    // The tool features: joins, cuts and new bodies, no scoped cuts; with
    // Adjust, rebuilt at every element as the original moved there.
    let mut first_operation = None;
    for (_, uid) in &seeds {
        let entry = ctx.feature_entry(*uid)?;
        if dressups.contains(uid) {
            if !matches!(entry.def, FeatureDef::Fillet(_) | FeatureDef::Chamfer(_)) {
                return Err(format!("{uid} is no fillet or chamfer"));
            }
            // A copy may have edges the original lacks (mitcad#3375).
            if let FeatureDef::Fillet(fillet) = &entry.def
                && fillet.sets.iter().any(|s| !s.optional().is_empty())
            {
                return Err(format!("{uid} rounds edges only where the body has them"));
            }
            continue;
        }
        if is_scoped_cut(ctx, *uid) {
            return Err(format!("{uid} is a scoped cut"));
        }
        let Some(tool_use) = replay_tool(ctx, *uid, Some(&*set))? else {
            return Err(format!("{uid} has no tool"));
        };
        if !matches!(
            tool_use.operation,
            Operation::Cut | Operation::Join | Operation::NewBody
        ) {
            return Err(format!("{uid} neither joins, cuts nor makes a body"));
        }
        first_operation.get_or_insert(tool_use.operation);
        if compute == ComputeOption::Adjust {
            let place = places
                .iter()
                .find(|p| p.feature == *uid)
                .expect("a place of the feature");
            let stored = ctx.feature_tool(*uid)?;
            // Only the tools rebuilt at their elements are compared: where
            // Adjust moves the stored tool, the copy is the moved tool
            // (mitcad#2815: an extrusion by distances rebuilds none).
            let rebuilt = adjust_rebuilt(ctx, set, &entry, place, elements)?;
            for (copy, element) in rebuilt.iter().zip(elements) {
                let Some(copy) = copy else {
                    continue;
                };
                let moved = placed_copy(
                    ctx,
                    &stored,
                    &place.steps,
                    &element.transform,
                    element.instance(ctx.uid),
                    false,
                )?;
                if !same_tool(ctx.kernel, copy, &moved) {
                    return Err(format!(
                        "{uid} is rebuilt otherwise at element {}",
                        element.index
                    ));
                }
            }
        }
    }
    stages.mark("checks");

    let touched = match input_shape(ctx, history[*first].uid, body) {
        Some(before) => Touched::Changed {
            body,
            before,
            after,
        },
        None if first_operation == Some(Operation::NewBody) => Touched::Made { after },
        None => return Err(format!("{body} did not exist before the features")),
    };

    // The body after each feature, where the pieces of split faces are
    // numbered (mitcad#3751).
    let shapes: Vec<K::Shape> = positions
        .iter()
        .filter_map(|at| history[*at].shape_set(body).cloned())
        .collect();
    let mut namer = Namer {
        pattern: ctx.uid,
        copied,
        dressups,
        pieces: Pieces::default(),
    };
    match touched {
        Touched::Changed {
            body,
            before,
            after,
        } => changed(
            ctx,
            set,
            elements,
            &mut namer,
            (body, &shapes),
            &before,
            &after,
            stages,
        ),
        Touched::Made { after } => made(
            ctx, set, places, elements, compute, &mut namer, &shapes, &after,
        ),
    }
}

/// Names the faces of the copies as the copy-by-copy build does.
struct Namer<'a> {
    pattern: FeatureUid,
    copied: &'a BTreeSet<FeatureUid>,
    dressups: &'a BTreeSet<FeatureUid>,
    /// The numbers of the copies' pieces of split faces ([`number_pieces`]).
    pieces: Pieces,
}

impl Namer<'_> {
    fn names(&self, element: &Element) -> CopyNames<'_> {
        CopyNames {
            pattern: self.pattern,
            copied: self.copied,
            dressups: self.dressups,
            instances: vec![element.instance(self.pattern)],
            placed: HashMap::new(),
            placed_vertices: HashMap::new(),
        }
    }

    /// The names of the copy at `elements[at]`.
    fn copy<'n>(&'n self, at: usize, element: &Element) -> CopyAt<'n> {
        CopyAt {
            namer: self,
            names: self.names(element),
            at,
        }
    }

    /// Whether the name is one the copies rename.
    fn renames(&self, name: &FaceName) -> bool {
        self.copied.contains(&name.feature) || self.dressups.contains(&name.feature)
    }

    /// The faces the features made, of `after`'s faces (those with a name
    /// `before` has not): each one's names parsed, after checking that the
    /// copy-by-copy build would name its copies as [`CopyNames`] does (the
    /// pieces of split faces numbered by [`number_pieces`]).
    fn made_faces(
        &self,
        after: &[FaceInfo],
        before: &HashSet<&str>,
    ) -> Result<Vec<(Vec<FaceName>, f64)>, String> {
        let mut made = Vec::new();
        for face in after {
            if face.names.iter().all(|n| before.contains(n.as_str())) {
                continue;
            }
            let mut names = Vec::with_capacity(face.names.len());
            for text in &face.names {
                let name: FaceName = text
                    .parse()
                    .map_err(|_| format!("a face named {text} that is no face name"))?;
                if self.renames(&name) {
                    // (A piece of a split face: numbered at each copy as
                    // the copy-by-copy build numbers it, mitcad#3751.)
                } else if !before.contains(text.as_str()) {
                    return Err(format!(
                        "a face the features made has a name of another feature ({text})"
                    ));
                }
                names.push(name);
            }
            made.push((names, face.area));
        }
        // A rounding's copy is on the copy's edges: one on faces the
        // pattern does not copy would be found by its place.
        let probe = Element {
            index: 1,
            transform: crate::transform::Transform::IDENTITY,
            cell: None,
        };
        let names = self.names(&probe);
        for (face_names, _) in &made {
            for name in face_names {
                if self.dressups.contains(&name.feature) && names.face(name).key == name.key {
                    return Err(format!(
                        "a rounding on faces the pattern does not copy ({name})"
                    ));
                }
            }
        }
        Ok(made)
    }
}

/// The names of one copy's faces as the copy-by-copy build gives them:
/// [`CopyNames`]' names, with the pieces of split faces numbered in the
/// copy's own order (mitcad#3751). A face of a copied feature is
/// `<pattern>:inst<k>(<face>)`, where the face keeps the piece numbers of
/// its feature's tool (the moved tool has them), and the pieces the
/// feature's operation or a later feature made are numbered after it,
/// `<pattern>:inst<k>(<face>)#<piece>`; a rounding's face is
/// `<pattern>:fillet(<the copy's edge>)#<piece>`. Each number is the place
/// of the copy's piece among the pieces it was numbered with, in the order
/// the kernel numbers pieces ([`Kernel::piece_order`]) where the copy lies.
struct CopyAt<'n> {
    namer: &'n Namer<'n>,
    names: CopyNames<'n>,
    /// The copy's element's position among the elements.
    at: usize,
}

impl CopyAt<'_> {
    fn face(&self, face: &FaceName) -> FaceName {
        let namer = self.namer;
        let mut base = face.clone();
        base.split.clear();
        if namer.dressups.contains(&face.feature) {
            FaceName {
                feature: namer.pattern,
                role: face.role.clone(),
                key: face.key.as_ref().map(|k| self.key(k)),
                split: self.numbered(&base, &face.split, 0),
            }
        } else if namer.copied.contains(&face.feature) {
            let inside = namer.pieces.inside(face);
            let mut inner = face.clone();
            inner.split.truncate(inside);
            let mut copy = self.names.face(&inner);
            copy.split.extend(self.numbered(&base, &face.split, inside));
            copy
        } else {
            face.clone()
        }
    }

    /// The copy's numbers of the pieces `split[from..]` of the face `base`.
    fn numbered(&self, base: &FaceName, split: &[u32], from: usize) -> Vec<u32> {
        (from..split.len())
            .map(|level| {
                let mut group = base.clone();
                group.split = split[..level].to_vec();
                self.namer
                    .pieces
                    .numbers
                    .get(&group)
                    .and_then(|copies| copies.get(self.at))
                    .and_then(|numbers| numbers.get(&split[level]))
                    .copied()
                    .unwrap_or(split[level])
            })
            .collect()
    }

    fn key(&self, key: &RoleKey) -> RoleKey {
        match key {
            RoleKey::Edge(edge) => RoleKey::Edge(Box::new(self.edge(edge))),
            RoleKey::Vertex(vertex) => RoleKey::Vertex(Box::new(self.vertex(vertex))),
            RoleKey::Face(face) => RoleKey::Face(Box::new(self.face(face))),
            other => other.clone(),
        }
    }

    fn edge(&self, edge: &EdgeName) -> EdgeName {
        let [a, b] = edge.faces();
        let mut copy = EdgeName::new(self.face(a), self.face(b));
        copy.index = edge.index;
        copy
    }

    fn vertex(&self, vertex: &VertexName) -> VertexName {
        let mut copy = VertexName::new(vertex.faces().iter().map(|f| self.face(f)))
            .expect("a vertex has faces");
        copy.index = vertex.index;
        copy
    }
}

/// The numbers the copies give the pieces of split faces (mitcad#3751).
#[derive(Default)]
struct Pieces {
    /// By the name the pieces were numbered after (the face's name with
    /// the piece numbers before them), the number each original piece's
    /// copy takes, for each element in order.
    numbers: HashMap<FaceName, Vec<HashMap<u32, u32>>>,
    /// The names of the faces of the copied features' tools.
    tools: HashMap<FeatureUid, Vec<FaceName>>,
}

impl Pieces {
    /// How many of the face's piece numbers its feature's tool has: those
    /// stay inside the copy's name, as the copy of the tool has them.
    fn inside(&self, face: &FaceName) -> usize {
        self.tools.get(&face.feature).map_or(0, |tool| {
            tool.iter()
                .filter(|t| {
                    t.role == face.role && t.key == face.key && face.split.starts_with(&t.split)
                })
                .map(|t| t.split.len())
                .max()
                .unwrap_or(0)
        })
    }
}

/// The names of `name`, and of the faces in the keys of a rounding's
/// names, whose pieces the copies number (`out`).
fn split_names(namer: &Namer<'_>, name: &FaceName, out: &mut Vec<FaceName>) {
    if !namer.renames(name) {
        return;
    }
    if !name.split.is_empty() && !out.contains(name) {
        out.push(name.clone());
    }
    if !namer.dressups.contains(&name.feature) {
        return;
    }
    match &name.key {
        Some(RoleKey::Edge(edge)) => {
            for face in edge.faces() {
                split_names(namer, face, out);
            }
        }
        Some(RoleKey::Vertex(vertex)) => {
            for face in vertex.faces() {
                split_names(namer, face, out);
            }
        }
        Some(RoleKey::Face(face)) => split_names(namer, face, out),
        _ => {}
    }
}

/// The numbers the copies at `elements` give the pieces of the split faces
/// among `names` (and in the keys of roundings' names), as the copy-by-copy
/// build numbers them: the pieces that share a name are numbered where
/// they were made, in the order the kernel numbers pieces in
/// ([`Kernel::piece_order`]), which depends on where they lie. Each group
/// of pieces is taken from the first of `stages` (the body after each of
/// the features, in timeline order) that has them, moved to each element
/// and ordered there. Piece numbers a copied feature's tool has stay its
/// own (the copy of the tool has them). An error where the pieces are not
/// all there where they were numbered, or the kernel does not order them.
fn number_pieces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    namer: &Namer<'_>,
    stages: &[K::Shape],
    names: &[FaceName],
    elements: &[Element],
) -> Result<Pieces, String> {
    let mut wanted = Vec::new();
    for name in names {
        split_names(namer, name, &mut wanted);
    }
    let mut pieces = Pieces::default();
    if wanted.is_empty() {
        return Ok(pieces);
    }
    let failed = |e: KernelError| e.to_string();
    // The copied features' tools' face names.
    for name in &wanted {
        if namer.dressups.contains(&name.feature)
            || !namer.copied.contains(&name.feature)
            || pieces.tools.contains_key(&name.feature)
        {
            continue;
        }
        let tool = ctx.feature_tool(name.feature)?;
        let tool_names = face_names(ctx.kernel, &tool)?;
        pieces.tools.insert(name.feature, tool_names);
    }
    // The groups of pieces to number: a face's name with the piece numbers
    // before the level numbered.
    let mut groups: Vec<FaceName> = Vec::new();
    for name in &wanted {
        let inside = if namer.dressups.contains(&name.feature) {
            0
        } else {
            pieces.inside(name)
        };
        for level in inside..name.split.len() {
            let mut group = name.clone();
            group.split.truncate(level);
            if !groups.contains(&group) {
                groups.push(group);
            }
        }
    }
    if groups.is_empty() {
        return Ok(pieces);
    }
    let kernel = ctx.kernel;
    // The stages' faces by their names, parsed and as the kernel has them.
    let mut stage_faces: Vec<Vec<Vec<(FaceName, String)>>> = Vec::with_capacity(stages.len());
    for stage in stages {
        let faces = kernel.faces(stage).map_err(failed)?;
        stage_faces.push(
            faces
                .into_iter()
                .map(|f| {
                    f.names
                        .into_iter()
                        .filter_map(|n| n.parse::<FaceName>().ok().map(|parsed| (parsed, n)))
                        .collect()
                })
                .collect(),
        );
    }
    // The stages moved to the elements, with each face's index by name.
    let mut moved: HashMap<(usize, usize), Moved<K::Shape>> = HashMap::new();
    for group in groups {
        // The piece number of `name` in this group.
        let piece_of = |name: &FaceName| -> Option<u32> {
            (name.feature == group.feature
                && name.role == group.role
                && name.key == group.key
                && name.split.len() == group.split.len() + 1
                && name.split.starts_with(&group.split))
            .then(|| name.split[group.split.len()])
        };
        let found = stage_faces.iter().enumerate().find_map(|(stage, faces)| {
            let members: Vec<(usize, &str, u32)> = faces
                .iter()
                .enumerate()
                .filter_map(|(i, names)| {
                    names.iter().find_map(|(name, text)| {
                        piece_of(name).map(|piece| (i, text.as_str(), piece))
                    })
                })
                .collect();
            (!members.is_empty()).then_some((stage, members))
        });
        let Some((stage, members)) = found else {
            return Err(format!(
                "the pieces of {group} are on no body of the features"
            ));
        };
        let mut numbers: Vec<u32> = members.iter().map(|(_, _, piece)| *piece).collect();
        numbers.sort_unstable();
        if numbers
            .iter()
            .enumerate()
            .any(|(k, piece)| *piece as usize != k)
        {
            return Err(format!(
                "the pieces of {group} are not all there where they were numbered"
            ));
        }
        let mut per_copy = Vec::with_capacity(elements.len());
        for (at, element) in elements.iter().enumerate() {
            let Moved { shape, index } = &*match moved.entry((stage, at)) {
                Entry::Occupied(found) => found.into_mut(),
                Entry::Vacant(entry) => {
                    let shape = kernel
                        .transform_shape(&stages[stage], &element.transform, None)
                        .map_err(failed)?;
                    let mut index = HashMap::new();
                    for (i, face) in kernel
                        .faces(&shape)
                        .map_err(failed)?
                        .into_iter()
                        .enumerate()
                    {
                        for name in face.names {
                            index.insert(name, i);
                        }
                    }
                    entry.insert(Moved { shape, index })
                }
            };
            let mut faces = Vec::with_capacity(members.len());
            for (_, name, _) in &members {
                let Some(i) = index.get(*name) else {
                    return Err(format!(
                        "the copy of {name} at element {} is lost",
                        element.index
                    ));
                };
                faces.push(*i);
            }
            let order = kernel.piece_order(shape, &faces).map_err(failed)?;
            let mut seen = vec![false; members.len()];
            let mut copy = HashMap::with_capacity(members.len());
            for (k, position) in order.iter().enumerate() {
                if *position >= members.len() || std::mem::replace(&mut seen[*position], true) {
                    return Err("the kernel ordered the pieces wrongly".to_owned());
                }
                copy.insert(members[*position].2, k as u32);
            }
            if copy.len() != members.len() {
                return Err("the kernel ordered the pieces wrongly".to_owned());
            }
            per_copy.push(copy);
        }
        pieces.numbers.insert(group, per_copy);
    }
    Ok(pieces)
}

/// A body as one of the features left it, moved to an element, with the
/// index of each of its faces by name ([`number_pieces`]).
struct Moved<S> {
    shape: S,
    index: HashMap<String, usize>,
}

/// The renames of the faces of `solid` for the copy at `elements[at]`.
fn renames(
    namer: &Namer<'_>,
    names_of: &[FaceName],
    at: usize,
    element: &Element,
) -> Vec<(FaceName, FaceName)> {
    let names = namer.copy(at, element);
    names_of
        .iter()
        .filter(|n| namer.renames(n))
        .map(|n| (n.clone(), names.face(n)))
        .filter(|(a, b)| a != b)
        .collect()
}

/// Every face name of a shape, parsed (names that do not parse stay out:
/// they are not renamed).
fn face_names<K: Kernel>(kernel: &K, shape: &K::Shape) -> Result<Vec<FaceName>, String> {
    let faces = kernel.faces(shape).map_err(|e| e.to_string())?;
    let mut out: Vec<FaceName> = Vec::new();
    for face in faces {
        for text in face.names {
            if let Ok(name) = text.parse::<FaceName>()
                && !out.contains(&name)
            {
                out.push(name);
            }
        }
    }
    Ok(out)
}

/// The copy of `solid` at `elements[at]`, named as the copy-by-copy build
/// names it.
fn copy_at<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    namer: &Namer<'_>,
    solid: &K::Shape,
    names_of: &[FaceName],
    (at, element): (usize, &Element),
) -> Result<K::Shape, String> {
    let moved = ctx
        .kernel
        .transform_shape(solid, &element.transform, None)
        .map_err(|e| e.to_string())?;
    let renames = renames(namer, names_of, at, element);
    if renames.is_empty() {
        return Ok(moved);
    }
    ctx.kernel
        .rename_faces(&moved, "", &renames)
        .map_err(|e| e.to_string())
}

/// The copies of the material the features removed and added, cut from
/// and joined to `body`, kept when the result is the copy-by-copy build's.
#[allow(clippy::too_many_arguments)]
fn changed<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    elements: &[Element],
    namer: &mut Namer<'_>,
    (body, shapes): (BodyUid, &[K::Shape]),
    before: &K::Shape,
    after: &K::Shape,
    stages: &mut Stages,
) -> Result<(), String> {
    let Some(now) = set.get(body).cloned() else {
        return Err(format!("{body} is not there at the pattern"));
    };
    let kernel = ctx.kernel;
    let failed = |e: KernelError| e.to_string();
    // What the copies are to give: the faces the features made.
    let before_faces = kernel.faces(before).map_err(failed)?;
    let after_faces = kernel.faces(after).map_err(failed)?;
    let before_names: HashSet<&str> = before_faces
        .iter()
        .flat_map(|f| f.names.iter().map(String::as_str))
        .collect();
    let made = namer.made_faces(&after_faces, &before_names)?;
    if made.is_empty() {
        return Err("the features made no face".to_owned());
    }
    let made_names: Vec<FaceName> = made.iter().flat_map(|(n, _)| n.iter().cloned()).collect();
    namer.pieces = number_pieces(ctx, namer, shapes, &made_names, elements)?;
    let namer = &*namer;
    let found = kernel.feature_changes(before, after).map_err(failed)?;
    if found.removed.is_empty() && found.added.is_empty() {
        return Err("the features changed nothing".to_owned());
    }
    stages.mark("changes");

    // The copies, each near the body and apart from every other body (a
    // copy-by-copy tool would reach that body too).
    let now_box = enclosing(kernel, &now)?;
    let mut others = Vec::new();
    for uid in set.uids() {
        if uid != body
            && let Some(shape) = set.get(uid)
        {
            others.push(enclosing(kernel, shape)?);
        }
    }
    let copies_of = |solids: &[&K::Shape]| -> Result<Vec<K::Shape>, String> {
        let mut out = Vec::with_capacity(solids.len() * elements.len());
        for solid in solids {
            let names_of = face_names(kernel, solid)?;
            for (at, element) in elements.iter().enumerate() {
                let copy = copy_at(ctx, namer, solid, &names_of, (at, element))?;
                let copy_box = enclosing(kernel, &copy)?;
                if !meet(&copy_box, &now_box) {
                    return Err(format!(
                        "the copy at element {} is off the body",
                        element.index
                    ));
                }
                if others.iter().any(|other| meet(&copy_box, other)) {
                    return Err(format!(
                        "the copy at element {} comes near another body",
                        element.index
                    ));
                }
                out.push(copy);
            }
        }
        Ok(out)
    };
    let removed = copies_of(&found.removed.iter().collect::<Vec<_>>())?;
    let added = copies_of(&found.added.iter().map(|a| &a.solid).collect::<Vec<_>>())?;
    stages.mark("copies");

    let bodies = set.uids();
    if !removed.is_empty() && !combine_copies(ctx, set, Operation::Cut, body, &removed)? {
        return Err("the removed material's copies reach nothing".to_owned());
    }
    stages.mark("cut");
    if !added.is_empty()
        && !glue_copies(ctx, set, body, &added)
        && !combine_copies(ctx, set, Operation::Join, body, &added)?
    {
        return Err("the added material's copies reach nothing".to_owned());
    }
    stages.mark("join");
    if set.uids() != bodies {
        return Err("the copies split the body or made a body".to_owned());
    }
    let Some(result) = set.get(body).cloned() else {
        return Err(format!("the copies took away {body}"));
    };

    // The result is the copy-by-copy build's: each copy's faces, with the
    // original's areas, and as many more faces, as much more volume and
    // area as the copies make.
    let result_faces = kernel.faces(&result).map_err(failed)?;
    let now_faces = kernel.faces(&now).map_err(failed)?;
    let n = elements.len() as f64;
    let gained = after_faces.len() as f64 - before_faces.len() as f64;
    if (result_faces.len() as f64 - now_faces.len() as f64 - n * gained).abs() > 0.5 {
        return Err(format!(
            "{} faces where the copies make {}",
            result_faces.len(),
            now_faces.len() as f64 + n * gained
        ));
    }
    let mut areas: HashMap<Vec<String>, Vec<f64>> = HashMap::new();
    for face in &result_faces {
        let mut key = face.names.clone();
        key.sort();
        areas.entry(key).or_default().push(face.area);
    }
    for (position, element) in elements.iter().enumerate() {
        let names = namer.copy(position, element);
        for (face_names, area) in &made {
            let mut key: Vec<String> = face_names
                .iter()
                .map(|n| names.face(n).to_string())
                .collect();
            key.sort();
            let found = areas.get_mut(&key).and_then(|list| {
                list.iter()
                    .position(|a| (a - area).abs() <= 1e-6 * area.abs().max(1.0))
                    .map(|i| list.swap_remove(i))
            });
            if found.is_none() {
                // For the trace: the names of the faces of that area of the
                // copy (the first material's, before the boolean), of the
                // result that the body before the pattern did not have, and
                // of the features' body.
                let of_area = |faces: &[FaceInfo], skip: &HashSet<&str>| -> String {
                    faces
                        .iter()
                        .filter(|f| (f.area - area).abs() <= 1e-6 * area.abs().max(1.0))
                        .filter(|f| !f.names.iter().all(|n| skip.contains(n.as_str())))
                        .take(6)
                        .map(|f| f.names.join(";"))
                        .collect::<Vec<_>>()
                        .join(" | ")
                };
                let none = HashSet::new();
                let now_names: HashSet<&str> = now_faces
                    .iter()
                    .flat_map(|f| f.names.iter().map(String::as_str))
                    .collect();
                let copy_faces = removed
                    .get(position)
                    .or_else(|| added.get(position))
                    .and_then(|copy| kernel.faces(copy).ok())
                    .unwrap_or_default();
                // The result's faces that carry one of the names, with
                // their areas (a face of another area or named otherwise).
                let named = result_faces
                    .iter()
                    .filter(|f| f.names.iter().any(|n| key.contains(n)))
                    .take(6)
                    .map(|f| format!("{} of area {}", f.names.join(";"), f.area))
                    .collect::<Vec<_>>()
                    .join(" | ");
                return Err(format!(
                    "the copy at element {} has no face {} of area {area} (the copy's faces of that area: {}; the result's new faces of it: {}; the features' faces of it: {}; the result's faces of these names: {})",
                    element.index,
                    key.join(";"),
                    of_area(&copy_faces, &none),
                    of_area(&result_faces, &now_names),
                    of_area(&after_faces, &none),
                    named
                ));
            }
        }
    }
    let (Some(result), Some(now), Some(before), Some(after)) = (
        measure(kernel, &result),
        measure(kernel, &now),
        measure(kernel, before),
        measure(kernel, after),
    ) else {
        return Err("the kernel does not measure the bodies".to_owned());
    };
    let volume = now.volume + n * (after.volume - before.volume);
    let area = now.area + n * (after.area - before.area);
    // Each of the four measures is a whole body's integral, good to about
    // its millionth: the result is compared with a sum of the body before
    // the copies and n times a difference of the features' bodies, so the
    // allowance is the millionth of all the measures that sum adds up
    // (mitcad#3815: on a vase with a rounding tangent to its side, the
    // copies built once and the copy-by-copy build measured within 0.004
    // mm3 of each other, 0.9 mm3 under the sum, 2e-6 of the body).
    let off = |got: f64, now: f64, before: f64, after: f64| {
        let wanted = now + n * (after - before);
        let measured = got.abs() + now.abs() + n * (after.abs() + before.abs());
        (got - wanted).abs() > 1e-6 * measured + 1e-6
    };
    if off(result.volume, now.volume, before.volume, after.volume) {
        // For the trace: what the body before the copies, the features'
        // change and the material copied measure (the material's volume
        // is the features' change where the copies are right).
        let material = |solids: &mut dyn Iterator<Item = &K::Shape>| -> f64 {
            solids
                .filter_map(|solid| measure(kernel, solid))
                .map(|m| m.volume)
                .sum()
        };
        let gained = material(&mut found.added.iter().map(|a| &a.solid));
        let lost = material(&mut found.removed.iter());
        let (got, was) = (result.volume, now.volume);
        let change = after.volume - before.volume;
        return Err(format!(
            "a volume of {got} where the copies make {volume} (the body {was} before the copies, the features changed it by {change}, their added material {gained} and removed {lost})"
        ));
    }
    if off(result.area, now.area, before.area, after.area) {
        return Err(format!(
            "an area of {} where the copies make {area}",
            result.area
        ));
    }
    Ok(())
}

/// The copies of the body the features made, as new bodies with the ids
/// the copy-by-copy build gives them: Adjust makes the bodies one element
/// after another, Identical makes them of the union of the copies of the
/// first feature's tool, in its solids' order.
#[allow(clippy::too_many_arguments)]
fn made<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    places: &[Placed],
    elements: &[Element],
    compute: ComputeOption,
    namer: &mut Namer<'_>,
    shapes: &[K::Shape],
    after: &K::Shape,
) -> Result<(), String> {
    let kernel = ctx.kernel;
    if kernel.solids(after).map_err(|e| e.to_string())?.len() != 1 {
        return Err("the features made a body of several solids".to_owned());
    }
    let after_faces = kernel.faces(after).map_err(|e| e.to_string())?;
    let made = namer.made_faces(&after_faces, &HashSet::new())?;
    let made_names: Vec<FaceName> = made.iter().flat_map(|(n, _)| n.iter().cloned()).collect();
    namer.pieces = number_pieces(ctx, namer, shapes, &made_names, elements)?;
    let namer = &*namer;
    let names_of = face_names(kernel, after)?;
    let order: Vec<usize> = match compute {
        ComputeOption::Adjust => (0..elements.len()).collect(),
        _ => {
            // The first tool feature's copies united, as Identical unites
            // them, and the element of each of its solids.
            let Some(tool) = places.iter().find(|p| !namer.dressups.contains(&p.feature)) else {
                return Err("no tool feature".to_owned());
            };
            let stored = ctx.feature_tool(tool.feature)?;
            let moved = moved_list(ctx, &stored, &tool.steps, elements)?;
            let solids = if moved.len() == 1 {
                moved
            } else {
                let refs: Vec<&K::Shape> = moved.iter().collect();
                let united = kernel.unite(&refs).map_err(|e| e.to_string())?;
                kernel.solids(&united).map_err(|e| e.to_string())?
            };
            if solids.len() != elements.len() {
                return Err(format!(
                    "{} solids of {} copies",
                    solids.len(),
                    elements.len()
                ));
            }
            let mut order = Vec::with_capacity(solids.len());
            for solid in &solids {
                let role = kernel
                    .faces(solid)
                    .map_err(|e| e.to_string())?
                    .iter()
                    .flat_map(|f| f.names.iter())
                    .find_map(|n| n.parse::<FaceName>().ok())
                    .filter(|n| n.feature == ctx.uid)
                    .map(|n| n.role);
                let Some(i) = elements
                    .iter()
                    .position(|e| Some(e.instance(ctx.uid).role()) == role)
                else {
                    return Err("a solid of no element".to_owned());
                };
                if order.contains(&i) {
                    return Err("two solids of one element".to_owned());
                }
                order.push(i);
            }
            order
        }
    };
    for i in order {
        let copy = copy_at(ctx, namer, after, &names_of, (i, &elements[i]))?;
        let uid = ctx.new_body();
        set.set(uid, copy);
    }
    Ok(())
}

/// Combines the copies with `body` in one boolean: their compound where
/// they stay apart, else their union. A boolean that fails is tried again
/// with each half of the copies (down to one copy, whose failure is the
/// pattern's). False when no copy reaches the body.
fn combine_copies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    operation: Operation,
    body: BodyUid,
    copies: &[K::Shape],
) -> Result<bool, String> {
    let saved = (set.clone(), ctx.next_body);
    let outcome = match tool_of(ctx.kernel, copies) {
        Ok(tool) => apply_tool_strays(ctx, set, operation, &[body], &tool, true),
        Err(e) => Err(e),
    };
    match outcome {
        Err(e) if copies.len() > 1 => {
            (*set, ctx.next_body) = saved;
            trace(ctx, || {
                format!(
                    "{} copies in one boolean failed ({e}): in halves",
                    copies.len()
                )
            });
            let (a, b) = copies.split_at(copies.len() / 2);
            let first = combine_copies(ctx, set, operation, body, a)?;
            let second = combine_copies(ctx, set, operation, body, b)?;
            Ok(first || second)
        }
        outcome => outcome,
    }
}

/// The copies of added material glued onto `body` in one join
/// ([`Kernel::glued_join`], mitcad#3815): each copy only touches the body,
/// on the part of the body's face its seam lies on, so its faces are kept
/// as they are (a rounding that leaves the body's face tangentially is not
/// worked out again, as the exact join works it out only to the kernel's
/// tolerance). False, with the body as it was, where the kernel does not
/// glue or the glued join is not the union of the body and the copies (a
/// copy that reaches into the body or misses it): the copies are then
/// joined as [`combine_copies`] joins them.
fn glue_copies<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    body: BodyUid,
    copies: &[K::Shape],
) -> bool {
    let Some(shape) = set.get(body).cloned() else {
        return false;
    };
    let tool = match tool_of(ctx.kernel, copies) {
        Ok(tool) => tool,
        Err(e) => {
            trace(ctx, || format!("no tool of the copies to glue ({e})"));
            return false;
        }
    };
    match ctx.kernel.glued_join(&shape, &tool) {
        Ok(Some(joined)) => {
            trace(ctx, || {
                format!("{} copies glued onto the body", copies.len())
            });
            set.set(body, joined);
            true
        }
        Ok(None) => {
            trace(ctx, || {
                format!(
                    "{} copies not glued: not the union of the body and the copies",
                    copies.len()
                )
            });
            false
        }
        Err(KernelError::Unsupported(_)) => false,
        Err(e) => {
            trace(ctx, || format!("{} copies not glued ({e})", copies.len()));
            false
        }
    }
}

/// The copies as one tool: their compound when their boxes stay apart
/// (each copy a solid of the boolean's tool as it is), else their union.
fn tool_of<K: Kernel>(kernel: &K, copies: &[K::Shape]) -> Result<K::Shape, String> {
    if let [one] = copies {
        return Ok(one.clone());
    }
    let boxes: Option<Vec<BoundingBox>> = copies
        .iter()
        .map(|c| kernel.enclosing_box(c).ok().flatten())
        .collect();
    let apart = boxes.is_some_and(|boxes| {
        let mut order: Vec<usize> = (0..boxes.len()).collect();
        order.sort_by(|&a, &b| boxes[a].min[0].total_cmp(&boxes[b].min[0]));
        !order.iter().enumerate().any(|(k, &i)| {
            order[k + 1..]
                .iter()
                .take_while(|&&j| boxes[j].min[0] <= boxes[i].max[0] + REACH)
                .any(|&j| meet(&boxes[i], &boxes[j]))
        })
    });
    if apart {
        match kernel.compound(copies) {
            Err(KernelError::Unsupported(_)) => {}
            tool => return tool.map_err(|e| e.to_string()),
        }
    }
    let refs: Vec<&K::Shape> = copies.iter().collect();
    kernel.unite(&refs).map_err(|e| e.to_string())
}

/// Whether two tools are the same: the same faces by name with the same
/// areas, and the same box.
fn same_tool<K: Kernel>(kernel: &K, a: &K::Shape, b: &K::Shape) -> bool {
    let faces = |s: &K::Shape| -> Option<Vec<(Vec<String>, f64)>> {
        let mut out: Vec<(Vec<String>, f64)> = kernel
            .faces(s)
            .ok()?
            .into_iter()
            .map(|f| (f.names, f.area))
            .collect();
        out.sort_by(|x, y| x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)));
        Some(out)
    };
    let (Some(fa), Some(fb)) = (faces(a), faces(b)) else {
        return false;
    };
    let same_faces = fa.len() == fb.len()
        && fa
            .iter()
            .zip(&fb)
            .all(|(x, y)| x.0 == y.0 && (x.1 - y.1).abs() <= 1e-6 * x.1.abs().max(1.0));
    let boxes = (kernel.enclosing_box(a), kernel.enclosing_box(b));
    let same_box = match boxes {
        (Ok(Some(x)), Ok(Some(y))) => (0..3).all(|i| {
            let size = (x.max[i] - x.min[i]).abs().max(1.0);
            (x.min[i] - y.min[i]).abs() <= 1e-6 * size && (x.max[i] - y.max[i]).abs() <= 1e-6 * size
        }),
        (Ok(None), Ok(None)) => true,
        _ => false,
    };
    same_faces && same_box
}

fn enclosing<K: Kernel>(kernel: &K, shape: &K::Shape) -> Result<BoundingBox, String> {
    kernel
        .enclosing_box(shape)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "a shape without a box".to_owned())
}

/// The shape's volume and area, None where the kernel does not measure.
fn measure<K: Kernel>(kernel: &K, shape: &K::Shape) -> Option<MassProperties> {
    kernel.mass_properties(shape).ok()
}
