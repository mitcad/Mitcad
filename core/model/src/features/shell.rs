// SPDX-License-Identifier: MIT
//! Shell: hollows one body. The removed faces become openings; without any
//! the body gets a closed void. The wall runs `inside` into the body and
//! `outside` out of it from its surface (one may be left out). With
//! `tangent_chain` (the default) the faces tangent to a removed face go
//! too; `rounded` rounds the outer corners (a rounded offset), else they
//! stay sharp.
//!
//! The outside of the wall keeps the body's face names; the inside is
//! `<shell>:offset(<face>)` and the end of the wall where a removed face was
//! `<shell>:offset_cap(<face>)`.
//!
//! Parts of the body no thicker than the wall stay solid with their own
//! faces, and the feature warns, naming the faces the wall does not fit
//! under (and the roundings it runs past); where nothing can be hollowed it
//! fails with that message (mitcad#1233).
//!
//! `face_thicknesses` give faces a wall thickness of their own
//! (mitcad#2443): each entry's faces get its `inside` and `outside` in
//! place of the shell's, a side it leaves out keeps the shell's. The kernel
//! offsets each face by its own thickness; faces that meet smoothly (and in
//! a rounded shell, faces joined by a rounding that cannot run from one
//! thickness to the other, mitcad#2488) take one thickness: with the
//! tangent chain the faces tangent to one take its thickness, and a face
//! joined so to one of another thickness is refused, both painted. Where
//! the walls around a face cannot meet its own thickness, the shell fails
//! painting that face.
//!
//! A body whose last changes are modelled straight threads (mitcad#3703):
//! with the wall only inside and no threaded face removed, the body as it
//! was before the threads is hollowed and the threads are cut again into
//! the hollowed body (a long thread's thousands of faces are more than
//! the kernel's offset can take); a wall no thicker than a thread's depth
//! is refused ([`ShellDef::before_threads`]).

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::mapping::map_params;
use super::thread::{ThreadDef, length_text};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo,
    FeatureOutput, References, is_false,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Kernel, KernelError, ShellFace, ShellSpec, ThreadSpec};
use crate::parameters::ParamId;
use crate::topo::FaceName;
use crate::transform::Transform;

/// Faces whose wall has a thickness of its own (mitcad#2443): `inside`
/// and `outside` in place of the shell's; a side left out keeps the
/// shell's. Only the sides the shell's wall has may be given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct ShellFaceThickness<P = ParamId> {
    pub faces: Vec<FaceName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inside: Option<P>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<P>,
}

/// The entries' values, each its own slots: `face_thicknesses[i].own_inside`
/// and `.own_outside`, so that their parameters read "Shell1 own_inside"
/// beside the shell's "Shell1 inside" (the label is the last part).
fn map_face_thicknesses<P, Q, E>(
    entries: &[ShellFaceThickness<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<ShellFaceThickness<Q>>, E> {
    entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            Ok(ShellFaceThickness {
                faces: entry.faces.clone(),
                inside: entry
                    .inside
                    .as_ref()
                    .map(|value| f(&format!("face_thicknesses[{i}].own_inside"), value))
                    .transpose()?,
                outside: entry
                    .outside
                    .as_ref()
                    .map(|value| f(&format!("face_thicknesses[{i}].own_outside"), value))
                    .transpose()?,
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct ShellDef<P = ParamId> {
    pub body: BodyUid,
    /// The faces to remove; none for a closed void.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inside: Option<P>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<P>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub tangent_chain: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub rounded: bool,
    /// Faces with a wall thickness of their own (mitcad#2443).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub face_thicknesses: Vec<ShellFaceThickness<P>>,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

impl<P> ShellDef<P> {
    pub const TYPE: &'static str = "shell";
    pub const BASE_NAME: &'static str = "Shell";

    map_params! {
        ShellDef {
            body: copy,
            faces: clone,
            inside: option,
            outside: option,
            tangent_chain: copy,
            rounded: copy,
            face_thicknesses: with(map_face_thicknesses),
        }
    }
}

impl FeatureInfo for ShellDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        for entry in &self.face_thicknesses {
            add_faces(&mut references, &entry.faces);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        if !self.faces.is_empty() {
            check_faces(ctx, &self.faces, "faces to remove")?;
        }
        if self.inside.is_none() && self.outside.is_none() {
            return Err("the shell needs an inside or an outside thickness".to_owned());
        }
        let mut listed: Vec<&FaceName> = Vec::new();
        for entry in &self.face_thicknesses {
            check_faces(ctx, &entry.faces, "faces with their own thickness")?;
            if entry.inside.is_none() && entry.outside.is_none() {
                return Err(face_error(
                    &entry.faces[0],
                    "faces with their own thickness need an inside or an outside thickness",
                ));
            }
            if (entry.inside.is_some() && self.inside.is_none())
                || (entry.outside.is_some() && self.outside.is_none())
            {
                return Err(face_error(&entry.faces[0], OWN_SIDES));
            }
            for face in &entry.faces {
                if self.faces.contains(face) {
                    return Err(face_error(
                        face,
                        "a face the shell removes cannot have its own thickness",
                    ));
                }
                if listed.contains(&face) {
                    return Err(face_error(
                        face,
                        "a face is given its own thickness more than once",
                    ));
                }
                listed.push(face);
            }
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let inside = self.inside.map_or(0.0, value);
        let outside = self.outside.map_or(0.0, value);
        thicknesses(inside, outside)?;
        for entry in &self.face_thicknesses {
            for own in [entry.inside, entry.outside].into_iter().flatten() {
                let own = value(own);
                if !(own > 0.0 && own.is_finite()) {
                    return Err(face_error(
                        &entry.faces[0],
                        &format!("a face's own thickness must be greater than zero, got {own}"),
                    ));
                }
            }
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

/// What a face's own thickness may be given for.
const OWN_SIDES: &str = "a face's own thickness can be given only on the sides of the shell's wall: \
     inside, outside or both, as the shell's thickness";

/// An error about a face of an entry, the face painted.
fn face_error(face: &FaceName, said: &str) -> String {
    crate::notice::placed(
        said,
        crate::notice::NoticePlace::face(face.to_string()),
        format!("face {face}: {said}"),
    )
}

/// An entry's thickness on one side of the wall: its own `given`, or the
/// shell's `shell` when it gives none. Refused on a side the shell's wall
/// has not (its thickness 0).
fn own_side<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    entry: &ShellFaceThickness,
    given: Option<ParamId>,
    shell: f64,
) -> Result<f64, String> {
    match given {
        Some(_) if shell == 0.0 => Err(face_error(&entry.faces[0], OWN_SIDES)),
        Some(id) => ctx.param(id),
        None => Ok(shell),
    }
}

fn thicknesses(inside: f64, outside: f64) -> Result<(), String> {
    if !(inside >= 0.0 && outside >= 0.0) {
        Err(format!(
            "shell thicknesses must not be negative, got {inside} inside and {outside} outside"
        ))
    } else if inside == 0.0 && outside == 0.0 {
        Err("the shell needs an inside or an outside thickness greater than zero".to_owned())
    } else {
        Ok(())
    }
}

impl<K: Kernel> Evaluate<K> for ShellDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let inside = match self.inside {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        let outside = match self.outside {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        thicknesses(inside, outside)?;
        let shape = ctx.surface_body(self.body)?;
        // A body whose last changes are modelled threads: hollowed as it was
        // before them, the threads cut again into the hollowed body
        // (mitcad#3703).
        let hollow = match self.before_threads(ctx, inside, outside)? {
            Some(hollow) => hollow,
            None => self.hollowed(ctx, &shape, inside, outside)?,
        };
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, hollow)],
            ..FeatureOutput::default()
        })
    }
}

/// A modelled thread among the body's last changes (mitcad#3703): the
/// feature and its definition.
type LastThread = (FeatureUid, ThreadDef);

/// A threaded face whose wall is no thicker than the thread is deep
/// (mitcad#3733): the face (as the body before the thread names it), the
/// wall under it, whether it is internal, and the refusal in words where
/// the wall cannot follow the thread.
struct ThinThread {
    face: FaceName,
    wall: f64,
    internal: bool,
    refusal: String,
}

/// The modelled threads that made the body's last changes before the
/// shell, in timeline order (mitcad#3703): the features before it that set
/// the body, back from the shell for as long as each is a modelled straight
/// thread (with an undercut or without since mitcad#3787: the undercut is
/// cut again with the thread, its depth part of the thread's,
/// [`ThreadDef::modelled_depth`]); none where the last feature that set
/// the body is something else.
fn last_threads<K: Kernel>(ctx: &EvalContext<'_, K>, body: BodyUid) -> Vec<LastThread> {
    let env = ctx.env;
    let mut threads = Vec::new();
    for result in env.history.iter().rev() {
        if !result.status.is_ok() || result.shape_set(body).is_none() {
            continue;
        }
        match env.feature(result.uid).map(|entry| &entry.def) {
            Some(FeatureDef::Thread(def)) if def.modeled && !def.tapers() => {
                threads.push((result.uid, def.clone()));
            }
            _ => break,
        }
    }
    threads.reverse();
    threads
}

impl ShellDef {
    /// The shell of a body whose last changes are modelled threads
    /// (mitcad#3703): the body as it was before the threads hollowed, and
    /// the threads cut again into the hollowed body on the same faces. A
    /// thread of many turns has thousands of faces, which the geometry
    /// kernel's offset of the threaded body cannot take in any useful time;
    /// the body before them has a few. Done where the wall runs only inside
    /// (the threaded faces stay where they are) and every face it names is
    /// on the body before the threads, none of them a threaded face; refused
    /// in words where the wall under a threaded face is not thicker than the
    /// thread's depth (the thread would cut through it). None where the
    /// shell is built on the threaded body as it is.
    fn before_threads<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        inside: f64,
        outside: f64,
    ) -> Result<Option<K::Shape>, String> {
        if inside <= 0.0 || outside > 0.0 {
            return Ok(None);
        }
        let threads = last_threads(ctx, self.body);
        let Some((first, _)) = threads.first() else {
            return Ok(None);
        };
        let Some(plain) = ctx.body_before(*first, self.body) else {
            return Ok(None);
        };
        // Each thread's faces on this body, as the body before the threads
        // names them.
        let mut threaded: Vec<(FeatureUid, &ThreadDef, Vec<FaceName>)> = Vec::new();
        for (uid, def) in &threads {
            let mut faces = Vec::new();
            for face in def.faces.iter().filter(|f| f.body == self.body) {
                let Ok(found) = ctx.face_or(&plain, &face.face, String::new) else {
                    return Ok(None);
                };
                faces.push(found);
            }
            threaded.push((*uid, def, faces));
        }
        // No face the shell removes is a threaded face, and every face it
        // names is on the body before the threads.
        let is_threaded =
            |face: &FaceName| threaded.iter().any(|(_, _, faces)| faces.contains(face));
        let named = self
            .faces
            .iter()
            .chain(self.face_thicknesses.iter().flat_map(|e| e.faces.iter()));
        for face in named {
            if is_threaded(face) {
                if self.faces.contains(face) {
                    return Ok(None);
                }
            } else if super::renamed::find_face(ctx.kernel, &plain, face).is_err() {
                return Ok(None);
            }
        }
        // The wall under each threaded face thicker than the thread's depth;
        // where it is not, its inside follows the thread (mitcad#3733,
        // `following`), or the shell is refused.
        let unit = ctx.env.params.context().default_length_unit;
        let mut thin: Option<ThinThread> = None;
        for (_, def, faces) in &threaded {
            for face in faces {
                let Ok(cylinder) = ctx.kernel.face_cylinder(&plain, face) else {
                    return Ok(None);
                };
                let depth = def.modelled_depth(ctx, &cylinder)?;
                let wall = match self
                    .face_thicknesses
                    .iter()
                    .find(|e| e.faces.contains(face))
                    .and_then(|e| e.inside)
                {
                    Some(id) => ctx.param(id)?,
                    None => inside,
                };
                if wall <= depth {
                    let said = format!(
                        "the shell's wall of {} is not thicker than the modeled thread's depth of \
                         {} under a threaded face: the thread would cut through the wall; make the \
                         wall thicker than the thread is deep",
                        length_text(wall, unit),
                        length_text(depth, unit)
                    );
                    let refusal = face_error(face, &said);
                    if thin.is_some() {
                        // (The wall follows one threaded face only.)
                        return Err(refusal);
                    }
                    thin = Some(ThinThread {
                        face: face.clone(),
                        wall,
                        internal: cylinder.internal,
                        refusal,
                    });
                }
            }
        }
        if let Some(thin) = thin {
            return self
                .following(ctx, &plain, &threaded, thin, inside, outside)
                .map(Some);
        }
        let mut hollow = self.hollowed(ctx, &plain, inside, outside)?;
        // The threads' own warnings are theirs, not the shell's.
        let (warnings, infos) = (ctx.warnings.len(), ctx.infos.len());
        for (uid, def, faces) in &threaded {
            let on: Vec<(FaceName, Option<Transform>)> =
                faces.iter().map(|face| (face.clone(), None)).collect();
            hollow = def.thread_on(ctx, *uid, self.body, &hollow, &on)?;
        }
        ctx.warnings.truncate(warnings);
        ctx.infos.truncate(infos);
        Ok(Some(hollow))
    }

    /// The shell of a body whose last change is a modelled thread whose
    /// depth the wall under its face does not exceed (mitcad#3733): the
    /// inside of the wall follows the thread (the offset of the threaded
    /// body), built by the kernel from the threaded body, the body before
    /// the thread hollowed by this shell and the thread's input as the
    /// thread builds it ([`Kernel::threaded_shell`]). Done for a closed
    /// void with sharp corners and one thread on one external face without
    /// end chamfers or fades; refused in the words of `thin` otherwise, and
    /// where the kernel builds no such shells.
    fn following<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        plain: &K::Shape,
        threads: &[(FeatureUid, &ThreadDef, Vec<FaceName>)],
        thin: ThinThread,
        inside: f64,
        outside: f64,
    ) -> Result<K::Shape, String> {
        let [(uid, def, faces)] = threads else {
            return Err(thin.refusal);
        };
        if !self.faces.is_empty()
            || self.rounded
            || faces.len() != 1
            || thin.internal
            || def.chamfer.is_some()
            || def.fade.is_some()
            || def.undercut.is_some()
        {
            return Err(thin.refusal);
        }
        let threaded = ctx.surface_body(self.body)?;
        let hollow_plain = self.hollowed(ctx, plain, inside, outside)?;
        let shell = ctx.uid;
        let wall = thin.wall;
        let mut unsupported = false;
        // The thread's own warnings are its, not the shell's.
        let (warnings, infos) = (ctx.warnings.len(), ctx.infos.len());
        let mut apply =
            |kernel: &K, shape: &K::Shape, spec: &ThreadSpec<'_>| -> Result<K::Shape, String> {
                match kernel.threaded_shell(shell, &threaded, shape, &hollow_plain, spec, wall) {
                    Ok(hollow) => Ok(hollow),
                    Err(KernelError::Unsupported(_)) => {
                        unsupported = true;
                        Err(String::new())
                    }
                    Err(error) => Err(kernel_error(error)),
                }
            };
        let hollow = def.thread_on_by(
            ctx,
            *uid,
            self.body,
            plain,
            std::slice::from_ref(&thin.face),
            &mut apply,
        );
        ctx.warnings.truncate(warnings);
        ctx.infos.truncate(infos);
        if unsupported {
            return Err(thin.refusal);
        }
        let hollow = hollow?;
        ctx.warn_notes(&hollow);
        Ok(hollow)
    }

    /// The kernel's shell of `shape`, the body or the body before its last
    /// modelled threads (mitcad#3703), with the faces the shell names on it.
    fn hollowed<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        shape: &K::Shape,
        inside: f64,
        outside: f64,
    ) -> Result<K::Shape, String> {
        let faces = require_faces(ctx, self.body, shape, &self.faces)?;
        // Each face with its own thickness, a side left out at the shell's
        // (mitcad#2443).
        let mut own = Vec::new();
        for entry in &self.face_thicknesses {
            let own_inside = own_side(ctx, entry, entry.inside, inside)?;
            let own_outside = own_side(ctx, entry, entry.outside, outside)?;
            for face in require_faces(ctx, self.body, shape, &entry.faces)? {
                own.push(ShellFace {
                    face,
                    inside: own_inside,
                    outside: own_outside,
                });
            }
        }
        let spec = ShellSpec {
            faces: &faces,
            inside,
            outside,
            tangent_chain: self.tangent_chain,
            rounded: self.rounded,
            own: &own,
        };
        let hollow = ctx
            .kernel
            .shell(ctx.uid, shape, &spec)
            .map_err(kernel_error)?;
        // Where the wall does not fit (parts no thicker than it, left solid)
        // or runs past faces too small for it to follow (mitcad#1233).
        ctx.warn_notes(&hollow);
        Ok(hollow)
    }
}

/// What the geometry notes about a shell it built (`shell_cavity.cpp`'s
/// `note_missing_walls`), listed here as whole messages, for one face and
/// for several, so that each is a template of the model's messages
/// (mitcad#6141). The geometry is C++, whose texts the template list is not
/// made from: without these a general template (`%1 is not %2`) took a note
/// apart and showed it half translated, saying the opposite. The feature
/// passes them on as the geometry words them; a test checks that the
/// geometry still says each of them.
pub const GEOMETRY_NOTES: [&str; 10] = [
    "the wall does not fit under a face; it is left solid there",
    "the wall does not fit under {plural_count} faces; the body is left solid there",
    "the inside of the wall runs past a face, which is too small or too tightly curved for it to follow",
    "the inside of the wall runs past {plural_count} faces, which are too small or too tightly curved for it to follow",
    "a rounding closes up at this wall thickness, which is not less than its radius; the inside of the wall meets in an edge there",
    "a rounding over {plural_count} faces closes up at this wall thickness, which is not less than its radius; the inside of the wall meets in an edge there",
    "the wall is thinner than {wall} mm beside a face: down to {thinnest} mm ({shortfall} mm less)",
    "the wall is thinner than {wall} mm beside {plural_count} faces: down to {thinnest} mm ({shortfall} mm less)",
    "the wall could not be measured beside a face; it may not be as thick as given there",
    "the wall could not be measured beside {plural_count} faces; it may not be as thick as given there",
];

/// The geometry's refusals of a shell whose wall was built but could not be
/// checked, as the geometry kernel raised an error in the check
/// (`shell_cavity.hpp`, mitcad#6268), listed here as whole messages for the
/// same reason as [`GEOMETRY_NOTES`]; a test checks that the geometry still
/// says each of them.
pub const GEOMETRY_REFUSALS: [&str; 4] = [
    "shell failed; the wall was built, but the geometry kernel raised an error while checking that it leaves the removed faces open",
    "shell failed; the wall was built, but the geometry kernel raised an error while checking that it is a valid solid",
    "shell failed; the wall was built, but the geometry kernel raised an error while checking that it keeps the other faces of the body whole",
    "shell failed; the wall was built, but the geometry kernel raised an error while checking that the body is hollow inside it",
];

/// What the geometry says of a shell's wall built with faces that cross each
/// other (its refusal) or cannot be drawn (its notes), which the kernel's
/// checker passes, and of a wall whose offset faces do not close up
/// (`wall_crossing.hpp`, mitcad#6761), listed as [`GEOMETRY_REFUSALS`] are.
pub const GEOMETRY_WALL_CHECKS: [&str; 4] = [
    "shell failed; the inside of the wall would cross itself where the walls of the painted faces meet",
    "the geometry kernel built the wall of a face broken, so it cannot be drawn there; try another wall thickness",
    "the geometry kernel built the walls of some faces broken, so they cannot be drawn there; try another wall thickness",
    "shell failed; the offset faces do not close up, most likely along the painted edges: the angle between the faces there fades out towards an end of the edge, which the geometry kernel's offset often cannot follow",
];

#[cfg(test)]
mod tests {
    //! Faces with their own thickness (mitcad#2443) with the mock kernel:
    //! what reaches the kernel, their parameters, and the refusals.

    use serde_json::{Value, json};

    use crate::FeatureStatus;
    use crate::test_support::{Block, block, def, side};
    use crate::topo::FaceName;

    /// Each note listed is still the geometry's (mitcad#6141).
    #[test]
    fn the_listed_notes_are_the_geometrys() {
        crate::test_support::assert_geometry_words(
            include_str!("../../../../geometry/src/shell_cavity.cpp"),
            &super::GEOMETRY_NOTES,
            &[
                &[
                    "the wall does not fit under ",
                    "a face",
                    "; it is",
                    " left solid there",
                ],
                &[
                    "the wall does not fit under ",
                    "{plural_count}",
                    " faces",
                    "; the body is",
                    " left solid there",
                ],
                &[
                    "the inside of the wall runs past ",
                    "a face",
                    ", which is",
                    " too small or too tightly curved for it to follow",
                ],
                &[
                    "the inside of the wall runs past ",
                    "{plural_count}",
                    " faces",
                    ", which are",
                    " too small or too tightly curved for it to follow",
                ],
                &[
                    "a rounding closes up at this wall thickness, which is not less than its radius; the inside of the wall meets in an edge there",
                ],
                &[
                    "a rounding over ",
                    "{plural_count}",
                    " faces",
                    " closes up at this wall thickness, which is not less than its radius; the inside of the wall meets in an edge there",
                ],
                &[
                    "the wall is thinner than ",
                    "{wall}",
                    " mm beside ",
                    "a face",
                    ": down to ",
                    "{thinnest}",
                    " mm (",
                    "{shortfall}",
                    " mm less)",
                ],
                &[
                    "the wall is thinner than ",
                    "{wall}",
                    " mm beside ",
                    "{plural_count}",
                    " faces",
                    ": down to ",
                    "{thinnest}",
                    " mm (",
                    "{shortfall}",
                    " mm less)",
                ],
                &[
                    "the wall could not be measured beside ",
                    "a face",
                    "; it may not be as thick as given there",
                ],
                &[
                    "the wall could not be measured beside ",
                    "{plural_count}",
                    " faces",
                    "; it may not be as thick as given there",
                ],
            ],
            &["{plural_count}", "{wall}", "{thinnest}", "{shortfall}"],
        );
    }

    /// Each refusal listed is still the geometry's (mitcad#6268).
    #[test]
    fn the_listed_refusals_are_the_geometrys() {
        let geometry = crate::test_support::joined_literals(include_str!(
            "../../../../geometry/src/shell_cavity.hpp"
        ));
        for refusal in super::GEOMETRY_REFUSALS {
            assert!(
                geometry.contains(&format!("\"{refusal}\"")),
                "the geometry no longer says \"{refusal}\""
            );
        }
    }

    /// So is each message of a wall with faces that cross or cannot be drawn
    /// (mitcad#6761).
    #[test]
    fn the_listed_wall_checks_are_the_geometrys() {
        let geometry = crate::test_support::joined_literals(include_str!(
            "../../../../geometry/src/wall_crossing.hpp"
        ));
        for said in super::GEOMETRY_WALL_CHECKS {
            assert!(
                geometry.contains(&format!("\"{said}\"")),
                "the geometry no longer says \"{said}\""
            );
        }
    }

    fn top(b: &Block) -> FaceName {
        FaceName::end(b.extrude, b.region.clone())
    }

    fn bottom(b: &Block) -> FaceName {
        FaceName::start(b.extrude, b.region.clone())
    }

    /// Adds a feature; the definition is built before the document is
    /// borrowed.
    macro_rules! add {
        ($b:ident, $value:expr $(,)?) => {{
            let value: Value = $value;
            $b.doc
                .add_feature(&def(value), None)
                .map(|added| added.uid)
                .map_err(|e| e.to_string())
        }};
    }

    fn history(b: &Block) -> String {
        b.doc
            .body_shape(b.body)
            .map_or_else(|| "none".to_owned(), |s| s.history.clone())
    }

    #[test]
    fn faces_with_their_own_thickness_reach_the_kernel() {
        let mut b = block();
        let shell = add!(
            b,
            json!({"type": "shell", "body": b.body, "faces": [top(&b)], "inside": 2.0,
                   "face_thicknesses": [{"faces": [bottom(&b)], "inside": 5.0}]}),
        )
        .unwrap();
        assert_eq!(b.doc.status(shell), Some(&FeatureStatus::Ok));
        let history = history(&b);
        assert!(
            history.ends_with(&format!(",2,0,own={}:5/0)", bottom(&b))),
            "{history}"
        );
        // Its own parameter, after the shell's.
        let names: Vec<String> = b
            .doc
            .parameters()
            .iter()
            .map(|p| p.comment().to_owned())
            .collect();
        assert!(names.contains(&"Shell1 inside".to_owned()), "{names:?}");
        assert!(names.contains(&"Shell1 own_inside".to_owned()), "{names:?}");
    }

    #[test]
    fn a_side_an_entry_leaves_out_keeps_the_shells() {
        let mut b = block();
        let front = side(b.extrude, 1, 0);
        add!(
            b,
            json!({"type": "shell", "body": b.body, "faces": [top(&b)],
                   "inside": 1.0, "outside": 1.5,
                   "face_thicknesses": [
                       {"faces": [bottom(&b)], "inside": 3.0},
                       {"faces": [front], "outside": 2.0}]}),
        )
        .unwrap();
        let history = history(&b);
        assert!(
            history.ends_with(&format!(
                ",1,1.5,own={}:3/1.5;{}:1/2)",
                bottom(&b),
                side(b.extrude, 1, 0)
            )),
            "{history}"
        );
    }

    #[test]
    fn wrong_entries_are_refused() {
        let mut b = block();
        let front = side(b.extrude, 1, 0);
        for (entries, said) in [
            (
                json!([{"faces": [bottom(&b)]}]),
                "need an inside or an outside thickness",
            ),
            (
                json!([{"faces": [bottom(&b)], "outside": 3.0}]),
                "only on the sides of the shell's wall",
            ),
            (
                json!([{"faces": [top(&b)], "inside": 3.0}]),
                "a face the shell removes cannot have its own thickness",
            ),
            (
                json!([{"faces": [front.clone()], "inside": 3.0},
                       {"faces": [front.clone()], "inside": 4.0}]),
                "more than once",
            ),
            (
                json!([{"faces": [bottom(&b)], "inside": 0.0}]),
                "must be greater than zero",
            ),
            (
                json!([{"faces": [], "inside": 3.0}]),
                "no faces with their own thickness selected",
            ),
        ] {
            let error = add!(
                b,
                json!({"type": "shell", "body": b.body, "faces": [top(&b)], "inside": 2.0,
                       "face_thicknesses": entries}),
            )
            .unwrap_err();
            assert!(error.contains(said), "{said}: {error}");
        }
    }

    /// An own inside thickness on a shell whose inside is 0 fails when it
    /// is computed, the face painted.
    #[test]
    fn a_side_the_wall_has_not_fails() {
        let mut b = block();
        let shell = add!(
            b,
            json!({"type": "shell", "body": b.body, "faces": [top(&b)],
                   "inside": 0.0, "outside": 2.0,
                   "face_thicknesses": [{"faces": [bottom(&b)], "inside": 3.0}]}),
        )
        .unwrap();
        let Some(FeatureStatus::Failed(message)) = b.doc.status(shell).cloned() else {
            panic!("expected a failure");
        };
        let said = message.agent_text();
        assert!(said.contains("sides of the shell's wall"), "{said}");
    }
}
