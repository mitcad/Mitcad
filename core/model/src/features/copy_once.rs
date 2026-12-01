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
//! copy's edge>)`. The removed copies are cut from the body, the added ones
//! joined to it, each in one boolean whose tool holds all the copies
//! ([`combine_copies`]: a compound of copies that stay apart, else their
//! union; a boolean that fails is tried again with each half of the copies,
//! down to single copies). New bodies are the made body's copies, given ids
//! in the order the copy-by-copy build gives them.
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
//!   the elements times what the features changed: a copy whose seam lies
//!   on no face of the body, or partly off it, leaves faces of its own or
//!   misses some (a kernel that does not measure volumes and areas keeps
//!   the copy-by-copy build);
//! - no body is split, made or reached besides the one the features
//!   changed.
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
use crate::topo::FaceName;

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

    let namer = Namer {
        pattern: ctx.uid,
        copied,
        dressups,
    };
    match touched {
        Touched::Changed {
            body,
            before,
            after,
        } => changed(ctx, set, elements, &namer, body, &before, &after, stages),
        Touched::Made { after } => made(ctx, set, places, elements, compute, &namer, &after),
    }
}

/// Names the faces of the copies as the copy-by-copy build does.
struct Namer<'a> {
    pattern: FeatureUid,
    copied: &'a BTreeSet<FeatureUid>,
    dressups: &'a BTreeSet<FeatureUid>,
}

impl Namer<'_> {
    fn names(&self, element: &Element) -> CopyNames<'_> {
        CopyNames {
            pattern: self.pattern,
            copied: self.copied,
            dressups: self.dressups,
            instances: vec![element.instance(self.pattern)],
            placed: HashMap::new(),
        }
    }

    /// Whether the name is one the copies rename.
    fn renames(&self, name: &FaceName) -> bool {
        self.copied.contains(&name.feature) || self.dressups.contains(&name.feature)
    }

    /// The faces the features made, of `after`'s faces (those with a name
    /// `before` has not): each one's names parsed, after checking that the
    /// copy-by-copy build would name its copies as [`CopyNames`] does.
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
                    // A piece of a face the copies would number after the
                    // pattern's name, not inside it.
                    if !name.split.is_empty() {
                        return Err(format!("a face the features made is split ({text})"));
                    }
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

/// The renames of the faces of `solid` for the copy at `element`.
fn renames(
    namer: &Namer<'_>,
    names_of: &[FaceName],
    element: &Element,
) -> Vec<(FaceName, FaceName)> {
    let names = namer.names(element);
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

/// The copy of `solid` at `element`, named as the copy-by-copy build names
/// it.
fn copy_at<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    namer: &Namer<'_>,
    solid: &K::Shape,
    names_of: &[FaceName],
    element: &Element,
) -> Result<K::Shape, String> {
    let moved = ctx
        .kernel
        .transform_shape(solid, &element.transform, None)
        .map_err(|e| e.to_string())?;
    let renames = renames(namer, names_of, element);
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
    namer: &Namer<'_>,
    body: BodyUid,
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
            for element in elements {
                let copy = copy_at(ctx, namer, solid, &names_of, element)?;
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
    if !added.is_empty() && !combine_copies(ctx, set, Operation::Join, body, &added)? {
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
        let names = namer.names(element);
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
                return Err(format!(
                    "the copy at element {} has no face {} of area {area} (the copy's faces of that area: {}; the result's new faces of it: {}; the features' faces of it: {})",
                    element.index,
                    key.join(";"),
                    of_area(&copy_faces, &none),
                    of_area(&result_faces, &now_names),
                    of_area(&after_faces, &none)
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
    let off = |got: f64, wanted: f64, scale: f64, change: f64| {
        (got - wanted).abs() > 1e-6 * (scale.abs() + n * change.abs()) + 1e-6
    };
    if off(
        result.volume,
        volume,
        now.volume,
        after.volume - before.volume,
    ) {
        return Err(format!(
            "a volume of {} where the copies make {volume}",
            result.volume
        ));
    }
    if off(result.area, area, now.area, after.area - before.area) {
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
fn made<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    places: &[Placed],
    elements: &[Element],
    compute: ComputeOption,
    namer: &Namer<'_>,
    after: &K::Shape,
) -> Result<(), String> {
    let kernel = ctx.kernel;
    if kernel.solids(after).map_err(|e| e.to_string())?.len() != 1 {
        return Err("the features made a body of several solids".to_owned());
    }
    let after_faces = kernel.faces(after).map_err(|e| e.to_string())?;
    namer.made_faces(&after_faces, &HashSet::new())?;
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
        let copy = copy_at(ctx, namer, after, &names_of, &elements[i])?;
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
