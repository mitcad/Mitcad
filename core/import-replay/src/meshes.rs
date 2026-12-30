// SPDX-License-Identifier: MIT
//! Mesh bodies the file stores (mitcad#1366): the triangles of the design's
//! mesh bodies ([`StoredGeometry::take_meshes`]), which no history
//! rebuilds, come in as base features.
//!
//! The timeline item that made them (`MeshFeature`) brings its meshes in
//! as one base feature in its component, where it stands on the timeline:
//! that is its translation, as the file's own base feature's stored bodies
//! are (an item suppressed in the file comes in suppressed). The meshes no
//! item took (an import of the stored bodies alone, or an item the replay
//! did not reach) come in at the end, one base feature per component. A
//! mesh body is a body without surfaces: the comparisons with the history
//! leave it out ([`crate::history::Sig::of`]).
//!
//! Later timeline steps on a mesh body whose type is not decoded
//! (mitcad#2899; the decoder lists them as the body's `steps`, and its
//! containers before a step that stored a new version of its triangles as
//! its `versions`): a conversion of the body into
//! a solid is tried as Convert Mesh on the body brought in, rebuilt as
//! planes and cylinders (rounds whose chords lie within the tolerance as
//! arcs, mitcad#5013) within [`CONVERT_ROUNDS_TOLERANCE`], then within
//! [`CONVERT_TOLERANCE`], and else as a solid of planar faces (curved
//! regions stay planar facets) within [`CONVERT_TOLERANCE`], each taken
//! only where the file's history after the step confirms it; where neither
//! does and the file's stored bodies stand in, the mesh body is hidden at
//! the end, as Convert Mesh hides the mesh it makes a solid of. Another
//! step on a mesh body (one that groups its triangles into faces) says so
//! in its report line.
//!
//! A step that moved a mesh body by a rigid motion (the decoder's `moves`
//! of the body, mitcad#2899: a step whose type is not decoded and which
//! stores a move's transform) is a Move of the body by that motion. The
//! file places the body where it stands after its moves, so the item that
//! made it brings it in where it stood before them (the placement with the
//! motions of the moves the replay makes taken back), and each move step
//! then moves it; a mesh body that comes in at the end stands where the
//! file places it, and a move step before that says so.
//!
//! [`StoredGeometry::take_meshes`]: crate::history::StoredGeometry::take_meshes

use mitcad_dump::{ItemState, TimelineItem};
use mitcad_model::{BaseInput, BodyLooks, BodyUid, ComponentUid, FeatureUid, ImportBody};
use serde_json::json;

use crate::geom::mm;
use crate::history::StoredMesh;
use crate::report::{InputProvenance, Outcome};
use crate::suppressed::{ROLLED_BACK, SUPPRESSED};
use crate::{Candidate, ImportKernel, Importer};

/// The base name of the file's step that converts a mesh body into a
/// solid (mitcad#2899).
pub(crate) const CONVERT_MESH: &str = "Convert Mesh";

/// The tolerance (mm) a conversion's later candidates rebuild the mesh
/// within: the import's default geometric tolerance (mitcad#224); the
/// file's own setting is not decoded.
const CONVERT_TOLERANCE: f64 = 0.01;

/// The tolerance (mm) the first candidate rebuilds the mesh within as
/// planes and cylinders (mitcad#5013, mitcad#5072): a mesh's chords across
/// a round of the design it was made from lie further from the round than
/// [`CONVERT_TOLERANCE`] (the reported backplate's 0.028 and 0.031 mm), and
/// the file's conversion makes each such round one curved face. Within
/// this tolerance Convert Mesh fits those rounds as arcs; the history must
/// confirm it as every candidate.
const CONVERT_ROUNDS_TOLERANCE: f64 = 0.05;

/// Why a conversion of a mesh body has no candidate.
const CONVERTED_MESH_MISSING: &str =
    "converts a mesh body into a solid, but that mesh body did not come in";

/// The note of a step that made a new version of a mesh body's triangles
/// (grouped into faces).
const MESH_VERSION_STEP: &str = "works on a mesh body and stores a new version of its triangles \
     grouped into faces; a mesh body brought in keeps no face groups, and this kind of step is not \
     decoded";

/// The note of another step on a mesh body.
const MESH_STEP: &str = "works on a mesh body; this kind of step is not decoded";

/// The note of a step that moved a mesh body, translated as a Move.
const MESH_MOVE: &str = "moves the mesh body by the rigid motion the step stores";

/// Why a move of a mesh body has no candidate: the body did not come in.
const MOVED_MESH_MISSING: &str = "moves a mesh body, but that mesh body did not come in";

/// Why a move of a mesh body has no candidate: the body came in where the
/// file places it after the move.
const MOVED_MESH_PLACED: &str = "moves a mesh body, which came in where the file places it after \
     this step";

/// The note of a move of a mesh body taken as the file stores it: the
/// file's history holds the solids only, so no state checks it.
const MESH_MOVE_UNCHECKED: &str =
    "taken as the file stores it: the file's history holds no mesh bodies to check it against";

/// Why a move of a mesh body did not come in.
const MESH_MOVE_FAILED: &str = "moves a mesh body, but the Move did not build";

/// The timeline item type of mesh bodies.
pub(crate) const MESH_FEATURE: &str = "MeshFeature";

/// The note of a mesh body item that came in as a base feature of its
/// meshes.
pub(crate) const FILE_MESHES: &str =
    "the file's mesh bodies as it stores them, as a base feature (a mesh has no history)";

/// The note of a mesh body item the file stores no mesh for.
const NO_MESHES: &str = "no mesh body: the file stores none for it";

impl<K: ImportKernel> Importer<'_, K> {
    /// A mesh body item (report entry `at`), suppressed in the file or
    /// not: its meshes as a base feature in its component.
    pub(crate) fn mesh_item(&mut self, at: usize, item: &TimelineItem, suppressed: bool) {
        let meshes = match item.f3d.as_ref().and_then(|f| f.object_id) {
            Some(id) => self.oracle.take_meshes(Some(id)),
            None => Vec::new(),
        };
        if meshes.is_empty() {
            self.note(
                at,
                Outcome::Skipped,
                if suppressed { SUPPRESSED } else { NO_MESHES },
            );
            return;
        }
        let name = self.report.items[at].name.clone();
        match self.add_meshes(Some(&name), meshes, self.component, true) {
            Ok(Some(uid)) => {
                let report = &mut self.report.items[at];
                report.features.push(uid.to_string());
                report.input_provenance = Some(InputProvenance::Read);
                // After the timeline marker, the marker goes before it at
                // the end, as before the other items there.
                if item.is_rolled_back == Some(true) && self.suppressed.rolled_from.is_some() {
                    self.note(
                        at,
                        Outcome::Parametric,
                        format!("{FILE_MESHES}; {ROLLED_BACK}"),
                    );
                } else {
                    self.note(at, Outcome::Parametric, FILE_MESHES);
                }
                // Suppressed with the run it is in (mitcad#180).
                if suppressed {
                    self.suppressed_in_run(at);
                }
            }
            Ok(None) => self.note(
                at,
                Outcome::Skipped,
                "none of its mesh bodies could be read (the warnings say why)",
            ),
            Err(e) => self.note(at, Outcome::Skipped, format!("its mesh bodies: {e}")),
        }
    }

    /// The mesh bodies no item took, at the end: a base feature of them
    /// per component.
    pub(crate) fn remaining_meshes(&mut self) {
        let mut groups: Vec<(ComponentUid, Vec<StoredMesh>)> = Vec::new();
        for mesh in self.oracle.take_meshes(None) {
            let component = self.components.of_body(mesh.component);
            match groups.iter_mut().find(|(c, _)| *c == component) {
                Some((_, list)) => list.push(mesh),
                None => groups.push((component, vec![mesh])),
            }
        }
        for (component, meshes) in groups {
            if let Err(e) = self.add_meshes(None, meshes, component, false) {
                self.report.warnings.push(format!("mesh bodies: {e}"));
            }
        }
    }

    /// One base feature of `meshes` in `component`, named `name`; `None`
    /// when none of them builds (each that does not is a warning). With
    /// `as_made` (the item that made them), each stands where it stood
    /// before the moves the replay makes ([`Self::moves_taken_back`]).
    fn add_meshes(
        &mut self,
        name: Option<&str>,
        meshes: Vec<StoredMesh>,
        component: ComponentUid,
        as_made: bool,
    ) -> Result<Option<FeatureUid>, String> {
        let mut bodies = Vec::new();
        let mut sources = Vec::new();
        // Each body's mesh body record (mitcad#1376).
        let mut records = Vec::new();
        // The records brought in before their moves (mitcad#2899).
        let mut before_moves = Vec::new();
        for mesh in meshes {
            let record = mesh.id;
            let back = record
                .filter(|_| as_made)
                .and_then(|r| self.moves_taken_back(r));
            let built = mesh.mesh.and_then(|mut m| {
                if let Some(back) = &back {
                    for p in &mut m.points {
                        *p = apply(back, *p);
                    }
                }
                self.doc
                    .kernel()
                    .triangle_body(&m.points, &m.triangles)
                    .map_err(|e| e.to_string())
            });
            if built.is_ok()
                && back.is_some()
                && let Some(r) = record
            {
                before_moves.push(r);
            }
            match built {
                Ok(shape) => {
                    bodies.push(ImportBody {
                        name: mesh.name,
                        color: None,
                        shape,
                        face_colors: Vec::new(),
                    });
                    sources.push(mesh.source);
                    records.push(record);
                }
                Err(e) => self
                    .report
                    .warnings
                    .push(format!("mesh body {} not brought in: {e}", mesh.source)),
            }
        }
        if bodies.is_empty() {
            return Ok(None);
        }
        let label = name.map_or_else(|| "Add Mesh Bodies".to_owned(), |n| format!("Add {n}"));
        let source = format!("{} ({})", self.report.label, sources.join(", "));
        let mut inputs = vec![BaseInput {
            name: name.map(str::to_owned),
            source: Some(source),
            component: Some(component),
            ..BaseInput::new(bodies)
        }];
        let imported = match self.doc.add_base_features(&label, inputs.clone()) {
            Ok(i) => i,
            // The name is taken: the default name.
            Err(e) if e.to_string().contains("already named") => {
                inputs[0].name = None;
                self.doc
                    .add_base_features(&label, inputs)
                    .map_err(|e| e.to_string())?
            }
            Err(e) => return Err(e.to_string()),
        };
        let uid = imported.first().map(|i| i.feature.uid);
        if let Some(e) = uid.and_then(|u| self.doc.status(u).and_then(|s| s.error())) {
            let e = e.to_owned();
            self.doc.undo();
            return Err(e);
        }
        // Body i of the base feature is mesh i (mitcad#1376): its material
        // and appearance come after the replay
        // (`mitcad-import-appearances`).
        if let Some(feature) = uid {
            for (i, record) in (0u32..).zip(records) {
                if let Some(record) = record {
                    self.mesh_bodies.push((record, BodyUid::new(feature, i)));
                }
            }
            self.meshes_before_moves.extend(before_moves);
        }
        Ok(uid)
    }

    /// The moves of a mesh body record (`_f3d.mesh_bodies[].moves`,
    /// mitcad#2899) that the replay makes: those whose step is on the
    /// timeline, of a type not decoded (a step `mesh_step` translates),
    /// neither suppressed nor after the timeline marker in the file (the
    /// file's placement holds neither).
    fn replayed_moves(&self, record: u64) -> Vec<(u64, [[f64; 4]; 4])> {
        let Some(body) = self
            .dump
            .f3d
            .as_ref()
            .and_then(|f| f.mesh_bodies.as_deref())
            .and_then(|b| b.iter().find(|b| b.id == Some(record)))
        else {
            return Vec::new();
        };
        let items = self.dump.timeline_items();
        body.moves
            .iter()
            .flatten()
            .filter_map(|m| Some((m.item?, m.transform?)))
            .filter(|(id, _)| {
                items.iter().any(|t| {
                    t.f3d.as_ref().and_then(|f| f.object_id) == Some(*id)
                        && t.object_type().is_none()
                        && t.file_state() == ItemState::Normal
                        && t.is_rolled_back != Some(true)
                })
            })
            .collect()
    }

    /// The motion (millimetres) that takes a mesh body from where the file
    /// places it back to where it stood before the moves the replay makes
    /// ([`Self::replayed_moves`]); `None` without any.
    fn moves_taken_back(&self, record: u64) -> Option<[[f64; 4]; 4]> {
        let moves = self.replayed_moves(record);
        if moves.is_empty() {
            return None;
        }
        // Placed = M_k ⋯ M_1 · before, so before = M_1⁻¹ ⋯ M_k⁻¹ · placed.
        let mut back = IDENTITY;
        for (_, m) in &moves {
            back = product(&back, &rigid_inverse(&in_mm(m)));
        }
        Some(back)
    }

    /// A step that moved a mesh body (report entry `at`), one the replay
    /// makes ([`Self::replayed_moves`]): its Move, read from the file, taken
    /// as it builds. The file's history states hold the solids only (a mesh
    /// body has no surfaces, [`crate::history::Sig::of`]), so a state can
    /// neither confirm nor refuse it: checked against the next state, the
    /// move of the body that state does not show was refused, and the
    /// conversion after it then made its solid where the mesh stood before
    /// the move (mitcad#2899: the backplate's second mesh 480 mm off). The
    /// conversion's state checks where the body stands. False for an item
    /// that is no such step.
    pub(crate) fn mesh_move_item(&mut self, at: usize, index: i64, item: &TimelineItem) -> bool {
        let Some(id) = item.f3d.as_ref().and_then(|f| f.object_id) else {
            return false;
        };
        let (records, _) = self.mesh_step_records(item);
        let [record] = records[..] else {
            return false;
        };
        if !self
            .replayed_moves(record)
            .iter()
            .any(|&(step, _)| step == id)
        {
            return false;
        }
        let candidate = match self.mesh_step(item) {
            Some(Ok(mut candidates)) if candidates.len() == 1 => candidates.remove(0),
            Some(Err(reason)) => {
                self.note(at, Outcome::Skipped, reason);
                return true;
            }
            _ => return false,
        };
        match self.try_candidate(index, &candidate, item.name()) {
            Ok(uids) => {
                self.accept_unchecked(at, index, &uids, &candidate, MESH_MOVE_UNCHECKED);
            }
            Err(e) => self.note(at, Outcome::Skipped, format!("{MESH_MOVE_FAILED}: {e}")),
        }
        true
    }

    /// The mesh body records (`_f3d.mesh_bodies[].id`) a timeline step
    /// works on, and whether it made a new version of one's triangles
    /// (mitcad#2899): empty for an item that is no such step.
    fn mesh_step_records(&self, item: &TimelineItem) -> (Vec<u64>, bool) {
        let Some(id) = item.f3d.as_ref().and_then(|f| f.object_id) else {
            return (Vec::new(), false);
        };
        let bodies = self
            .dump
            .f3d
            .as_ref()
            .and_then(|f| f.mesh_bodies.as_deref())
            .unwrap_or(&[]);
        let mut records = Vec::new();
        let mut made = false;
        for body in bodies {
            if body.steps.as_deref().is_some_and(|s| s.contains(&id))
                && let Some(record) = body.id
            {
                records.push(record);
                made |= body.versions.iter().flatten().any(|v| v.item == Some(id));
            }
        }
        (records, made)
    }

    /// The mesh bodies brought in for these records.
    fn mesh_bodies_of(&self, records: &[u64]) -> Vec<BodyUid> {
        records
            .iter()
            .filter_map(|r| {
                self.mesh_bodies
                    .iter()
                    .find(|(record, _)| record == r)
                    .map(|&(_, uid)| uid)
            })
            .collect()
    }

    /// A timeline step on mesh bodies whose type is not decoded
    /// (mitcad#2899): a conversion's candidates, Convert Mesh on its one
    /// mesh body rebuilt as planes and cylinders within
    /// [`CONVERT_ROUNDS_TOLERANCE`], then [`CONVERT_TOLERANCE`], then as a
    /// solid of planar faces within [`CONVERT_TOLERANCE`] (each a guess the
    /// file's history must confirm: the step's own
    /// settings are not decoded); why another step is not translated;
    /// `None` for an item that is no step on a mesh body.
    pub(crate) fn mesh_step(
        &mut self,
        item: &TimelineItem,
    ) -> Option<Result<Vec<Candidate>, String>> {
        let (records, made) = self.mesh_step_records(item);
        if records.is_empty() {
            return None;
        }
        // A move of the mesh body (mitcad#2899): a Move by the motion the
        // step stores, read from the file.
        let id = item.f3d.as_ref().and_then(|f| f.object_id);
        if let [record] = records[..]
            && let Some(motion) = id.and_then(|id| {
                self.replayed_moves(record)
                    .into_iter()
                    .find(|&(step, _)| step == id)
                    .map(|(_, m)| m)
            })
        {
            let bodies = self.mesh_bodies_of(&records);
            let [body] = bodies[..] else {
                return Some(Err(MOVED_MESH_MISSING.to_owned()));
            };
            if !self.meshes_before_moves.contains(&record) {
                return Some(Err(MOVED_MESH_PLACED.to_owned()));
            }
            let m = in_mm(&motion);
            let mut c = Candidate::new(json!({
                "type": "move",
                "bodies": [body.to_string()],
                "transform": {"type": "free", "matrix": [m[0], m[1], m[2]]},
            }))
            .with_note(MESH_MOVE);
            c.input_provenance = InputProvenance::Read;
            return Some(Ok(vec![c]));
        }
        let base = item.f3d.as_ref().and_then(|f| f.base_name.as_deref());
        if base != Some(CONVERT_MESH) {
            return Some(Err(
                if made { MESH_VERSION_STEP } else { MESH_STEP }.to_owned()
            ));
        }
        let [body] = self.mesh_bodies_of(&records)[..] else {
            return Some(Err(CONVERTED_MESH_MISSING.to_owned()));
        };
        let candidates = [
            (
                "analytic",
                CONVERT_ROUNDS_TOLERANCE,
                "the mesh rebuilt as planes and cylinders",
            ),
            (
                "analytic",
                CONVERT_TOLERANCE,
                "the mesh rebuilt as planes and cylinders",
            ),
            (
                "faceted",
                CONVERT_TOLERANCE,
                "the mesh made a solid of planar faces, its curved regions as planar facets",
            ),
        ]
        .into_iter()
        .map(|(mode, tolerance, note)| {
            let mut c = Candidate::new(json!({
                "type": "mesh_convert",
                "body": body.to_string(),
                "mode": mode,
                "tolerance": tolerance,
            }));
            c.guess = true;
            c.note = Some(format!(
                "{note} within {tolerance} mm (the step's settings are not decoded)"
            ));
            c.input_provenance = InputProvenance::Inferred;
            c
        })
        .collect();
        Some(Ok(candidates))
    }

    /// The mesh bodies of conversions the file's stored bodies stood in for
    /// (mitcad#2899), hidden after the replay: the stored solid replaces
    /// the mesh it was made of, as Convert Mesh hides its mesh body. Part of
    /// the import's undo step.
    pub(crate) fn hide_converted_meshes(&mut self) {
        let dump = self.dump;
        let mut hide: Vec<BodyUid> = Vec::new();
        for (position, item) in dump.timeline_items().iter().enumerate() {
            if item.object_type().is_some()
                || item.f3d.as_ref().and_then(|f| f.base_name.as_deref()) != Some(CONVERT_MESH)
            {
                continue;
            }
            let index = item.index.unwrap_or(position as i64);
            let fell_back = self
                .report
                .items
                .iter()
                .any(|r| r.index == index && r.outcome == Outcome::Fallback);
            if !fell_back {
                continue;
            }
            let (records, _) = self.mesh_step_records(item);
            hide.extend(self.mesh_bodies_of(&records));
        }
        // One command for them all (mitcad#6827).
        let mut looks = BodyLooks::default();
        for uid in hide {
            if self.doc.body_shape(uid).is_none() || !self.doc.body_attributes(uid).visible {
                continue;
            }
            if let Err(e) = looks.set_visible(self.doc, uid, false) {
                self.report
                    .warnings
                    .push(format!("a converted mesh body could not be hidden: {e}"));
            }
        }
        if let Err(e) = self.doc.set_body_looks("Hide Converted Meshes", looks) {
            self.report.warnings.push(format!(
                "the converted mesh bodies could not be hidden: {e}"
            ));
        }
    }
}

/// The identity matrix.
const IDENTITY: [[f64; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// A motion of the file (row-major, its translation in centimetres) in
/// millimetres.
fn in_mm(m: &[[f64; 4]; 4]) -> [[f64; 4]; 4] {
    let mut out = *m;
    for row in out.iter_mut().take(3) {
        row[3] = mm(row[3]);
    }
    out
}

/// The product `a · b` of two row-major 4×4 matrices.
fn product(a: &[[f64; 4]; 4], b: &[[f64; 4]; 4]) -> [[f64; 4]; 4] {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}

/// The inverse of a rotation and a translation: the transposed rotation and
/// the translation taken back through it.
fn rigid_inverse(m: &[[f64; 4]; 4]) -> [[f64; 4]; 4] {
    let mut out = IDENTITY;
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = m[c][r];
        }
        out[r][3] = -(0..3).map(|k| m[k][r] * m[k][3]).sum::<f64>();
    }
    out
}

/// A point mapped by a row-major 4×4 affine matrix.
fn apply(m: &[[f64; 4]; 4], p: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|r| m[r][0] * p[0] + m[r][1] * p[1] + m[r][2] * p[2] + m[r][3])
}
