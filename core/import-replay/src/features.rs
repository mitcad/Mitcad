// SPDX-License-Identifier: MIT
//! Timeline items as MitCad feature definitions (`reference/README.md`; the IR
//! field mappings of the F1, F2 and F4 import tables).
//!
//! Each item gives candidates, best first. What the dump leaves open (the
//! stream decoder knows how many profiles an extrude uses but not which,
//! the direction may be uncertain, fillet edges are not decoded) becomes
//! several candidates, and the ASM history picks the one whose result
//! the file has; without a history only the first, which is not a guess,
//! is used.

use std::collections::{BTreeSet, HashMap, HashSet};

use mitcad_dump::{
    ChamferDetail, CoilDetail, Definition, Detail, EdgeSet, EmbossDetail, ExtrudeDetail,
    ExtrudeF3d, FilletDetail, Fingerprint, Geometry, Reference, RevolveDetail, SketchDetail,
    TimelineItem,
};
use mitcad_model::assembly::inverse;
use mitcad_model::datum::Datum;
use mitcad_model::features::{SketchOutput, SketchPlane};
use mitcad_model::sketch::regions::Region;
use mitcad_model::sketch::solve::SolverItem;
use mitcad_model::{
    BodyUid, ComponentUid, FaceName, FeatureUid, Kernel, OccurrenceUid, SketchFrame, TopoName,
    Transform,
};
use serde_json::{Value, json};

use crate::geom::{self, mm, mm3};
use crate::history::{Sig, StoredBody};
use crate::refs::Section;
use crate::report::{InputProvenance, Outcome};
use crate::scaffold::CandidateCore;
use crate::sketch::{self, inactive, position_error};
use crate::snap;
use crate::{Candidate, Guesses, Importer, SketchInfo, linked, refs};

// A line of the import's trace stamped with its clock, as lib.rs's `trace!`
// (defined after this module): a sketch's steps (mitcad#5868), so that the
// gap to the next stamped line is the step's time. A corpus design's three
// sketches of about 4900 linked curves each took 47 to 61 s apiece between
// two stamped lines, with nothing in the trace saying which step took it.
macro_rules! trace {
    ($($arg:tt)*) => {
        if crate::tracing() {
            eprintln!("import: [{:.2}] {}", crate::trace_clock(), format!($($arg)*));
        }
    };
}

// Extrusions whose sketch the file no longer has: the profile read from
// the item's result in the history (mitcad#3359).
mod history_profiles;
use history_profiles::Gone;

// Mid planes between a face and a sketch the file no longer has: the
// sketch's plane found by mirroring (mitcad#4227).
mod deleted_sketch_planes;

// The note of a sketch whose derived offsets are left out, saying how they
// missed the file's geometry (mitcad#5581).
mod offset_left_out;
use offset_left_out::derived_left_out;

// The regions a `.sldprt` extrusion's file lists, taken where the stored
// bodies agree with them (mitcad#5499).
mod listed_regions;

// Where the results of a derived offset meet, measured along the solved
// curves (mitcad#5533).
mod offset_joints;

/// Items whose candidates depend on the bodies before them (edges found
/// against the replay, faces extruded), so a fallback before them may make
/// them work.
pub(crate) fn depends_on_bodies(item: &TimelineItem) -> bool {
    match item.object_type() {
        Some(
            "FilletFeature" | "ChamferFeature" | "CombineFeature" | "ReplaceFaceFeature"
            | "DeleteFaceFeature" | "MoveFaceFeature" | "DraftFeature",
        ) => true,
        // Paths, rails or sections of edges (mitcad#34).
        Some("SweepFeature" | "PipeFeature" | "LoftFeature") => crate::sweeps::uses_edges(item),
        // An extrusion of a face (no profile decoded).
        Some("ExtrudeFeature") => match &item.detail {
            Some(Detail::Extrude(d)) => profiles_of(&d.profile, &d.other).is_empty(),
            _ => false,
        },
        _ => false,
    }
}

/// The largest error of solved sketch points accepted, mm.
const SKETCH_TOLERANCE: f64 = 1e-4;
/// How far (mm) the points of reference curves may move where the sketch
/// is solved with them free (`sketch::position_error_slack`).
const REFERENCE_SLACK: f64 = 0.05;
/// How far (turns) a coil's retry shifts the seams of the helix's pieces
/// (`piece_shift`, mitcad#235): on a coil whose cut gave the file's state
/// only with its seams moved, shifts of 1/12 to 1/4 of a turn worked.
const COIL_PIECE_SHIFT: f64 = 1.0 / 6.0;
/// Most faces of other components' placed bodies an offset plane is tried
/// on (`offset_bases`, mitcad#3988).
const PLACED_FACES: usize = 16;

/// The note of an extrusion whose profile is the stored copy of a face the
/// design no longer has ([`Importer::stored_face_profiles`], mitcad#4225).
const STORED_PROFILE_FACE: &str = "its profile is the face as the file keeps it: the face \
     picked is no longer in the design";

pub(crate) fn param(r: &Option<Reference>) -> Option<&mitcad_dump::ParameterRef> {
    r.as_ref().and_then(Reference::parameter)
}

/// Whether every entity of a datum's definition is one the file names
/// outright ([`is_direct`]); there is at least one. A path's entities count
/// too (mitcad#4177): its first definition is the path in the file's order
/// from the start of its first entity at the file's distance, which
/// `datum_item` keeps only where the plane lies where the file has it; the
/// others (the path the other way round, the distance from its other end)
/// are guesses, as before.
fn direct_entities(def: &Definition) -> bool {
    // (A tangent plane without the plane its angle is measured from has it
    // guessed.)
    if def.definition_type.as_deref() == Some("ConstructionPlaneTangentDefinition")
        && def.planar_entity.is_none()
    {
        return false;
    }
    let mut entities: Vec<Reference> = def.planar_entity.iter().cloned().collect();
    let path = def
        .other
        .get("pathEntities")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    entities.extend(
        def.other
            .values()
            .filter_map(Value::as_object)
            .chain(path.filter_map(Value::as_object))
            .filter(|m| m.contains_key("kind"))
            .map(|m| Reference::from_map(m.clone())),
    );
    !entities.is_empty() && entities.iter().all(is_direct)
}

/// Whether a datum's entity is one the file names outright (an origin or
/// construction datum of the timeline; a face, edge or vertex found in the
/// history; a sketch entity), not one known only by its geometry
/// (mitcad#186).
fn is_direct(r: &Reference) -> bool {
    let named = |c: &mitcad_dump::ConstructionRef| {
        c.origin.clone().flatten().is_some() || c.timeline_index.flatten().is_some()
    };
    match r {
        Reference::ConstructionPlane(c)
        | Reference::ConstructionAxis(c)
        | Reference::ConstructionPoint(c) => named(c),
        Reference::Face(fp) => fp.point_on_face.is_some(),
        Reference::Edge(fp) => fp.mid_point.is_some(),
        Reference::Vertex(fp) => fp.point.is_some(),
        Reference::SketchEntity(_) => true,
        // The plane of the profile's sketch.
        Reference::Profile(p) => p.sketch_timeline_index.flatten().is_some(),
        _ => false,
    }
}

/// Why items of a type that changes bodies are not translated
/// (mitcad#43); the history's states stand in for them.
pub(crate) fn not_translated(object_type: &str) -> Option<&'static str> {
    Some(match object_type {
        "FlangeFeature" => "a sheet metal flange: not translated (MitCad has no sheet metal)",
        "PCBFeature" => "an electronics board: not translated",
        "MirrorComponent" => {
            "mirrors a component into a new one: not translated (the stored bodies stand in)"
        }
        "ComponentFromBodies" => {
            "moves bodies into a new component: not translated (the stored bodies stand in)"
        }
        // (mitcad#641) The derive follows the other design, which the file
        // does not hold, and none of this design's parameters. Where its
        // bodies alone come in from its state, the base feature of them is
        // its translation (mitcad#3993, `stored_as_base` in lib.rs); this
        // reason stays for a fallback that brings more than they.
        "ExternalDerived" => {
            "bodies derived from another design, which the file does not hold: static in the \
             source too, its stored bodies stand in"
        }
        _ => return None,
    })
}

/// An extrusion's extent to try: (extent, flip, guess, length swept in mm
/// when known).
type ExtentChoice = (Value, bool, bool, Option<f64>);

/// A sketch's plane: the definition's `plane` and `plane_link` (a face of
/// another component, mitcad#225), the plane's frame and import notes.
type SketchPlaneChoice = (Value, Option<Value>, SketchFrame, Vec<String>);

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// A parameter reference as a value: the imported parameter's name, or
    /// its value (mm or rad).
    pub fn value(&self, r: &Option<Reference>) -> Option<Value> {
        let p = param(r)?;
        if let Some(name) = p.name.as_deref().and_then(|n| self.params.get(n)) {
            return Some(json!(name));
        }
        let v = p.value?;
        // Angles are radians in both; counts (unit "") have no unit.
        let raw = p
            .unit
            .as_deref()
            .is_some_and(|u| u.is_empty() || u.contains("deg") || u.contains("rad"));
        Some(json!(if raw { v } else { mm(v) }))
    }

    pub fn value_or(&self, r: &Option<Reference>, what: &str) -> Result<Value, String> {
        self.value(r).ok_or_else(|| format!("no {what}"))
    }

    /// Whether a parameter's value is zero (an unused taper).
    fn is_zero(r: &Option<Reference>) -> bool {
        param(r).and_then(|p| p.value).is_none_or(|v| v == 0.0)
    }

    // Sketches.

    /// Imports a sketch; `copy` imports it again into the item's component,
    /// moved from its own component's coordinates by the transform (see
    /// [`Importer::copy_sketch`]).
    pub(crate) fn import_sketch(
        &mut self,
        index: i64,
        item: &TimelineItem,
        copy: Option<&Transform>,
    ) -> Result<(FeatureUid, Outcome, String), String> {
        let Some(Detail::Sketch(detail)) = &item.detail else {
            return Err("no sketch data".to_owned());
        };
        let frame = sketch_frame(detail).ok_or("the sketch's placement was not decoded")?;
        let frame = copy.map_or(frame, |t| t.apply_frame(&frame));
        // A sketch of the root component that the features using it put
        // into a placed component: its frame is in the root's coordinates
        // (mitcad#3358: texts drawn in the design's context on faces of
        // two moved components came in 0.7 mm off them, on fixed planes,
        // and their cuts missed the bodies).
        let into_component = self.root_sketch_placement(index, copy);
        let frame = match &into_component {
            Some(into) => into.apply_frame(&frame),
            None => frame,
        };
        // The point of the file's record of the face the sketch is drawn
        // on (mitcad#4081): it picks the face among several of the replay
        // in the sketch's plane (a face split in two by a groove). Found in
        // the history by the face's names, it is in the face's body's
        // coordinates (none for a copy, whose bodies are others); an
        // external dump's is moved as the frame is.
        let face_point = match &detail.reference_plane {
            Some(Reference::Face(fp)) => fp.point_on_face.map(mm3).and_then(|p| {
                if fp.f3d.is_some() {
                    return copy.is_none().then_some(linked::FacePoint::OnBody(p));
                }
                let p = copy.map_or(p, |t| t.apply_point(p));
                Some(linked::FacePoint::InFrame(
                    into_component.as_ref().map_or(p, |t| t.apply_point(p)),
                ))
            }),
            _ => None,
        };
        // Where the file's record of that face says it is (mitcad#4318):
        // the component whose history holds its names and the placement
        // of the occurrence it was selected in. They pick the face of
        // another component among several in the sketch's plane that hold
        // all of its points alike (none for a copy, whose faces are
        // others). The placement is in the coordinates of the item's
        // component in the file (the root's for a sketch the file gives
        // the root as owner), taken here into the design's.
        let face_owner = match &detail.reference_plane {
            Some(Reference::Face(fp)) if copy.is_none() => {
                fp.f3d
                    .as_ref()
                    .map_or_else(Default::default, |f| linked::FaceOwner {
                        component: f.component.and_then(|c| self.components.of_object(c)),
                        context: f
                            .context
                            .as_ref()
                            .and_then(crate::components::transform)
                            .and_then(|t| {
                                if self.components.in_root_at(index).is_some() {
                                    return Some(t);
                                }
                                let target = self.sketch_target()?;
                                Some(self.doc.path_transform(&target).after(&t))
                            }),
                    })
            }
            _ => linked::FaceOwner::default(),
        };
        trace!("{:?}: sketch step: translating its curves", item.name());
        let mut parts = sketch::translate(detail, &self.params);
        sketch::trace_off_plane(detail);
        sketch::trace_fixed_points(detail);
        // The texts that follow the file's text parameters (mitcad#664).
        let doc_params = self.doc.parameters();
        parts.text_values = sketch::text_values(&parts, self.params.texts_of(index), &|name| {
            doc_params
                .find(name)
                .and_then(|id| doc_params.text(id))
                .map(str::to_owned)
        });
        let name = item.name();
        let start = self.doc.undo_depth();
        let owned = self.components.is_owned(index);
        // A sketch of the root: its frame is in the item's component's
        // coordinates (moved there above), whoever the file gives as owner.
        let in_root = self.components.in_root_at(index).is_some();
        let (plane, plane_link, plane_frame, mut notes) = self.sketch_plane(
            detail,
            &frame,
            name,
            copy,
            owned,
            in_root,
            &parts.positions,
            face_point,
            &face_owner,
        )?;
        // The curves on the edges of the face the sketch lies on within the
        // file's tolerance, exactly on them (a point two of them share where
        // their curves meet); then the other linked curves on the geometry
        // they follow (the stored numbers are rounded, the replay's edges
        // are exact).
        trace!("{name:?}: sketch step: its plane found; putting curves on its face's edges");
        let carriers = self.face_carriers(&plane, &frame);
        let on_edges = sketch::edges::snap_to_edges(
            &mut parts.entities,
            &mut parts.positions,
            &carriers,
            sketch::edges::EDGE_TOLERANCE,
        );
        if crate::tracing() && !on_edges.is_empty() {
            eprintln!("import: {name:?}: curves put on the edges of its face: {on_edges:?}");
        }
        if !on_edges.is_empty() {
            notes.push(format!(
                "{} curves within {} mm of the edges of the face it lies on put on them",
                on_edges.len(),
                sketch::edges::EDGE_TOLERANCE
            ));
        }
        // The edges the linked curves may follow (mitcad#225): the sketch's
        // own component's and, through their occurrences, the other
        // components'. A copy keeps its own component's, as fixed geometry.
        let target = if parts.linked > 0 && copy.is_none() {
            self.sketch_target()
        } else {
            None
        };
        trace!("{name:?}: sketch step: gathering the edges its linked curves may follow");
        let sources = match &target {
            Some(t) => self.edge_sources(t, &frame, linked::points_box(&parts)),
            None => Vec::new(),
        };
        // The projection rule's choice of edge per curve, made once: the
        // snap puts the curve on that edge's projection and the projection
        // follows the same edge (mitcad#227).
        trace!(
            "{name:?}: sketch step: choosing among {} edges for its linked curves",
            sources.len()
        );
        let mut choices = if target.is_some() {
            linked::choices(&parts, &frame, &sources)
        } else {
            Vec::new()
        };
        // Copies in place of the body under the sketch: its own edge.
        let plane_body = plane
            .get("body")
            .and_then(Value::as_str)
            .and_then(|b| b.parse::<BodyUid>().ok());
        if let Some(body) = plane_body {
            linked::prefer_own_body(&mut choices, &sources, body);
        }
        trace!("{name:?}: sketch step: snapping its linked curves onto the edges' projections");
        let snapped = if parts.linked > 0 {
            let own = owned && target.is_some();
            let edges = if own {
                sources.iter().map(|e| e.curve.clone()).collect()
            } else {
                let component = (copy.is_some() || owned).then_some(self.component);
                self.replay_edges(component)
            };
            let preferred = if own {
                linked::preferred(&choices)
            } else {
                Vec::new()
            };
            let kept = sketch::edges::points_of(&parts.entities, &on_edges);
            snap::snap_linked_keeping(&mut parts, &frame, &edges, &kept, &preferred)
        } else {
            snap::Snapped::default()
        };
        // Those that follow one edge as projections.
        trace!("{name:?}: sketch step: making the linked curves that follow one edge projections");
        let mut resolved = match &target {
            Some(t) => linked::resolve(&mut parts, &frame, &sources, &choices, t, &mut |e| {
                self.edge_curves(e, t)
            }),
            None => linked::Resolved::default(),
        };
        // The others that are the projection of an edge of any kind, or of
        // several edges end to end (mitcad#389).
        if let Some(t) = &target
            && parts.linked > resolved.projections.len()
        {
            trace!(
                "{name:?}: sketch step: looking for edges end to end under {} linked curves left",
                parts.linked - resolved.projections.len()
            );
            let made: Vec<&str> = resolved
                .projections
                .iter()
                .flat_map(|p| p["entities"].as_array().into_iter().flatten())
                .filter_map(Value::as_str)
                .collect();
            let skip: Vec<usize> = parts
                .entities
                .iter()
                .enumerate()
                .filter(|(_, e)| e["id"].as_str().is_some_and(|id| made.contains(&id)))
                .map(|(i, _)| i)
                .collect();
            let mut read = linked::BodyEdgeCurves::new();
            let mut found = linked::chains(
                &parts,
                &frame,
                &sources,
                &skip,
                plane_body,
                refs::geometric_tolerance(),
                &mut |e| self.edge_curves_of_bodies(e, t, &mut read),
            );
            // Their corners where the replay's edges meet (mitcad#2921).
            linked::close_corners(
                &parts.entities,
                &frame,
                &mut found,
                refs::geometric_tolerance(),
            );
            if crate::tracing() {
                for c in &found {
                    eprintln!(
                        "import:   linked {} follows {} edges: {:?}",
                        parts.entities[c.entity]["id"],
                        c.edges.len(),
                        c.edges
                            .iter()
                            .map(|k| &sources[*k].edge)
                            .collect::<Vec<_>>()
                    );
                }
            }
            linked::resolve_chains(&mut parts, &frame, &sources, &found, t, &mut resolved);
        }
        // The others that are the projection of an earlier sketch's curve
        // (mitcad#3767): a label sketch tracing the rectangle a pocket was
        // cut from, whose edges a rounding shortened; a shaft's outline
        // projected into the next sketch before any body (mitcad#3768); a
        // revolution's profile linked to the radius line of the sketch the
        // wings are drawn in (mitcad#3765).
        trace!("{name:?}: sketch step: following earlier sketches' curves and lost links");
        let mut sketch_curves: Option<Vec<linked::SketchCurve>> = None;
        if target.is_some() && parts.linked > resolved.projections.len() {
            let curves = sketch_curves.get_or_insert_with(|| self.sketch_curve_sources(&frame));
            linked::resolve_sketch_curves(&mut parts, &frame, curves, &mut resolved);
        }
        // Fixed curves on linked curves made projections of edges: copies of
        // earlier projections whose link the file lost, which follow the same
        // edges (mitcad#3771). After the sketch curves above, whose test
        // counts the linked curves' projections only.
        if let Some(t) = &target {
            linked::lost_links(
                &mut parts,
                &frame,
                &sources,
                &choices,
                t,
                &mut resolved,
                &mut |e| self.edge_curves(e, t),
            );
        }
        // Its lone points where a curve of an earlier sketch crosses its
        // plane, as linked sections of that curve (mitcad#3765: the
        // profile's outer line ends on the wings' tip arc's crossing). The
        // earlier sketches' curves are gathered only for a sketch with such
        // points.
        if target.is_some() && !linked::lone_points(&parts, &resolved).is_empty() {
            let curves = sketch_curves.get_or_insert_with(|| self.sketch_curve_sources(&frame));
            let sections =
                linked::resolve_sketch_sections(&mut parts, &frame, curves, &mut resolved);
            if sections > 0 {
                notes.push(format!(
                    "{sections} points where curves of earlier sketches cross its plane as their \
                     linked sections (inferred from where they lie)"
                ));
            }
        }
        if crate::tracing() && parts.linked > 0 {
            eprintln!(
                "import: {name:?} in {} (owned {owned}, seen at {target:?}): {} linked curves, {} edges they may follow, {} projections ({} of other components)",
                self.component,
                parts.linked,
                sources.len(),
                resolved.projections.len(),
                resolved.other
            );
        }
        // Distances between a line or a point and a planar face or a
        // construction plane (mitcad#3697, mitcad#3699): from the face's
        // section with the sketch's plane or the plane's guide line, a
        // projection of its own (after the linked curves', which it is none
        // of).
        trace!("{name:?}: sketch step: measuring its distances to faces and planes");
        let face_sections = self.face_dimensions(&mut parts, &frame, copy.is_some());
        if face_sections.made > 0 {
            notes.push(format!(
                "{} distances to faces or construction planes measured from where they cross the \
                 sketch's plane",
                face_sections.made
            ));
        }
        // Offsets to lines off the sketch's plane, which the file keeps in
        // space (mitcad#4123).
        if parts.in_space > 0 {
            notes.push(format!(
                "{} offset dimensions to lines off the sketch's plane held as the file's \
                 distances in space",
                parts.in_space
            ));
        }
        // Distances and lengths between ends off the sketch's plane, which
        // the file keeps in space (mitcad#4176).
        if parts.linear_in_space > 0 {
            notes.push(format!(
                "{} distances or lengths between points off the sketch's plane held as the \
                 file's distances in space",
                parts.linear_in_space
            ));
        }
        let frame_def = geom::relative_frame(&plane_frame, &frame);
        let made_params = self.offset_params(&mut parts);
        // Every constraint and dimension the file has, active (level 0); the
        // fewest that keep the sketch off the file's geometry inactive and
        // everything else active (level 1, mitcad#721); all of them
        // inactive, without the patterns and offsets (level 2).
        let all_items = inactive::item_ids(&parts.constraints, &parts.dimensions);
        // The curves the file keeps as reference geometry (linked to the model)
        // are locked in place; where their positions do not meet exactly (the
        // ends two of them share lie off one of them) no solution keeps them
        // all: they are tried free too, each level.
        let unlocked_entities: Vec<Value> = parts
            .entities
            .iter()
            .cloned()
            .map(|mut e| {
                if e["reference"] == true
                    && let Some(map) = e.as_object_mut()
                {
                    map.remove("fixed");
                }
                e
            })
            .collect();
        // Free, but with the points that hold the sketch's own curves (a
        // linked arc's end an own circle passes through) where the file has
        // them, tried first: the reference curves' inconsistency then stays
        // in their other points instead of moving the own curves.
        let pinned =
            sketch::pinned_reference_points(&parts.entities, &parts.constraints, &parts.dimensions);
        let pinned_entities: Vec<Value> = unlocked_entities
            .iter()
            .cloned()
            .map(|mut e| {
                if e["type"] == "point" && e["id"].as_str().is_some_and(|id| pinned.contains(id)) {
                    e["fixed"] = json!(true);
                }
                e
            })
            .collect();
        let has_reference = parts
            .entities
            .iter()
            .any(|e| e["reference"] == true && e["fixed"] == true);
        let has_derived = parts.offsets.iter().any(|o| o["derived"] == true);
        let reference_points =
            sketch::reference_points(&parts.entities, &parts.constraints, &parts.dimensions);
        let mut last = String::new();
        // How the solves with the derived offsets kept missed the file's
        // geometry (mitcad#5581): the least distance one of them lay from
        // it, and whether the model refused one; said where they are left
        // out, so that a corpus run's log tells why without a run of its own.
        let mut derived_miss: Option<f64> = None;
        let mut derived_refused = false;
        // Where the derived offsets' results meet: the file's joints may lie
        // along the curves from MitCad's (mitcad#5533).
        let derived_joints = offset_joints::joints(&parts.entities, &parts.offsets);
        // The model's first refusal of a sketch with them kept (mitcad#5533).
        let mut derived_refusal: Option<String> = None;
        // Level 1 searches one variant only (mitcad#723): the first whose
        // sketch solves with everything inactive, where the import before
        // inactive items solved without constraints. A variant that does not
        // costs one sketch add; the search up to about 66.
        let mut searched = false;
        // The touches the file's numbers hold and no constraint does (a
        // circle its sizes put on a line, mitcad#4168), numbered after the
        // sketch's own items. Held only those a solve within the geometric
        // tolerance lost where its regions changed: each level 0 variant
        // again with them, right after it without them. The smooth joins
        // among them (a line ending where it runs on into an arc or circle)
        // are held at level 0 from the first solve on: a solve meets them
        // only as double roots, nearly singular, and moved the rest of a
        // hook's sketch by up to 4e-4 mm on the way (mitcad#4391).
        let first_free = parts
            .constraints
            .iter()
            .chain(&parts.dimensions)
            .chain(&parts.patterns)
            .chain(&parts.offsets)
            .filter_map(|v| v["id"].as_str()?.strip_prefix('k')?.parse::<usize>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        let touches = sketch::touches::implied(&parts.entities, &parts.constraints, first_free);
        if crate::tracing() && !touches.is_empty() {
            let list: Vec<String> = touches
                .iter()
                .map(|t| {
                    format!(
                        "{} {}",
                        t["type"].as_str().unwrap_or_default(),
                        [&t["a"], &t["b"], &t["point"], &t["entity"]]
                            .iter()
                            .filter_map(|v| v.as_str())
                            .collect::<Vec<_>>()
                            .join("/")
                    )
                })
                .collect();
            eprintln!("import:   {name:?}: touches its numbers hold: {list:?}");
        }
        let derived: Vec<Value> = parts
            .offsets
            .iter()
            .chain(&parts.patterns)
            .cloned()
            .collect();
        let joins = sketch::touches::joins(&touches, &parts.entities, &parts.constraints, &derived);
        if crate::tracing() && !joins.is_empty() {
            eprintln!(
                "import:   {name:?}: smooth joins held: {:?}",
                joins
                    .iter()
                    .map(|t| format!(
                        "{}/{}",
                        t["a"].as_str().unwrap_or_default(),
                        t["b"].as_str().unwrap_or_default()
                    ))
                    .collect::<Vec<_>>()
            );
        }
        let held: std::cell::RefCell<Vec<Value>> = Default::default();
        for level in 0..3 {
            // Reference curves locked (with the linked ones that follow an
            // edge as projections, then without), then free with the points
            // that hold the own curves pinned, then free; offsets MitCad
            // derives from their chains (round corners), then without those.
            // At level 0, where a solve moved the points within the tolerance
            // and changed the regions, each variant again with the touches,
            // before the next variant (mitcad#4391: a hook's sketch kept its
            // regions with its reference curves free, the arc of a slot moved
            // 1.2e-5 mm, and a cut whose tool touches that arc's face in the
            // file left slivers of it; with its reference curves locked and
            // the touches held it is the file's).
            let variants = [
                (false, false, true, true),
                (false, false, true, false),
                (true, true, true, false),
                (true, false, true, false),
                (false, false, false, true),
                (false, false, false, false),
                (true, true, false, false),
                (true, false, false, false),
            ];
            // Each variant as it is, then with the touches held, then (where
            // the first solve kept the regions but parted curve ends the
            // file keeps at one place, and the solve with them held did not
            // keep the sketch) as it is again, kept as before (mitcad#5072).
            let mut ends_parted = false;
            let mut as_before = false;
            // How far the first solve that parted those ends moved the
            // sketch: the solve with them held is kept only where it moves
            // it no farther (within [`sketch::touches::ENDS_MOVE`]).
            let mut parted_error: Option<f64> = None;
            for ((unlocked, pin, keep_derived, project), phase) in
                variants.iter().flat_map(|v| [(*v, 0u8), (*v, 1), (*v, 2)])
            {
                let touch = phase == 1;
                match phase {
                    0 => {
                        ends_parted = false;
                        as_before = false;
                        parted_error = None;
                    }
                    1 => as_before = ends_parted,
                    _ => {
                        if !as_before {
                            continue;
                        }
                    }
                }
                if touch && (level > 0 || held.borrow().is_empty()) {
                    continue;
                }
                if unlocked && !has_reference
                    || pin && pinned.is_empty()
                    || !keep_derived && !has_derived
                    || project && resolved.projections.is_empty()
                {
                    continue;
                }
                if touch && crate::tracing() {
                    eprintln!(
                        "import:   {name:?}: again with the touches it lost held: {:?}",
                        held.borrow()
                    );
                }
                let entities = if pin {
                    &pinned_entities
                } else if unlocked {
                    &unlocked_entities
                } else {
                    &parts.entities
                };
                let check = SketchCheck {
                    unlocked,
                    positions: &parts.positions,
                    reference_points: &reference_points,
                    entities,
                    joints: if keep_derived { &derived_joints } else { &[] },
                };
                // The sketch with the constraints and dimensions of
                // `off` inactive; patterns and offsets named there are
                // left out.
                let def_with = |off: &BTreeSet<String>| -> Value {
                    let left = |v: &Value| !v["id"].as_str().is_some_and(|id| off.contains(id));
                    let mut constraints = inactive::mark(&parts.constraints, off);
                    if level == 0 {
                        constraints.extend(joins.iter().cloned());
                    }
                    if touch {
                        constraints.extend(held.borrow().iter().cloned());
                    }
                    let mut def = json!({"type": "sketch", "plane": plane, "entities": entities,
                                     "constraints": constraints,
                                     "dimensions": inactive::mark(&parts.dimensions, off),
                                     "texts": parts.texts});
                    if let Some(link) = &plane_link {
                        def["plane_link"] = link.clone();
                    }
                    // Texts that follow the file's text parameters
                    // (mitcad#664).
                    if !parts.text_values.is_empty() {
                        def["text_values"] = json!(parts.text_values);
                    }
                    if project {
                        def["projections"] = json!(resolved.projections);
                    }
                    // The faces' sections, whatever is tried for the
                    // linked curves (mitcad#3697).
                    if !face_sections.projections.is_empty() {
                        let mut all = if project {
                            resolved.projections.clone()
                        } else {
                            Vec::new()
                        };
                        all.extend(face_sections.projections.iter().cloned());
                        def["projections"] = json!(all);
                    }
                    // Patterns and offsets go with the constraints.
                    if level < 2 {
                        def["patterns"] = parts
                            .patterns
                            .iter()
                            .filter(|v| left(v))
                            .cloned()
                            .collect::<Vec<_>>()
                            .into();
                        def["offsets"] = parts
                            .offsets
                            .iter()
                            .filter(|v| left(v) && (keep_derived || v["derived"] != true))
                            .cloned()
                            .collect::<Vec<_>>()
                            .into();
                    }
                    if let Some(f) = &frame_def {
                        def["frame"] = serde_json::to_value(f).expect("serializes");
                    }
                    def
                };
                let mut off: BTreeSet<String> = match level {
                    0 => BTreeSet::new(),
                    1 => {
                        // Everything inactive first: whether the file's
                        // positions solve at all, and what of the constraints
                        // and dimensions they do not meet. Then the fewest of
                        // them inactive.
                        let everything: BTreeSet<String> = all_items.iter().cloned().collect();
                        if everything.is_empty() || searched {
                            continue;
                        }
                        let Some(unmet) = self.sketch_attempt(&def_with(&everything), name, &check)
                        else {
                            continue;
                        };
                        searched = true;
                        if crate::tracing() {
                            eprintln!("import:   {name:?}: not met in the file: {unmet:?}");
                        }
                        inactive::fewest(&unmet, &all_items, &mut |set| {
                            self.sketch_attempt(&def_with(set), name, &check).is_some()
                        })
                    }
                    _ => all_items.iter().cloned().collect(),
                };
                // The level as the file has it; then, where the file's own
                // positions break some of its constraints (a sketch that was
                // not solved again after the geometry it is linked to
                // changed), with those inactive.
                for round in 0..2 {
                    let def = def_with(&off);
                    let depth = self.doc.undo_depth();
                    trace!(
                        "{name:?}: sketch step: solving: level {level}, reference curves {}, \
                         projections {project}, {} items inactive, round {round}",
                        if pin {
                            "pinned"
                        } else if unlocked {
                            "free"
                        } else {
                            "locked"
                        },
                        off.len()
                    );
                    match self.add_sketch_def(&def, name) {
                        Ok(uid) => {
                            let output = self.doc.sketch_output(uid);
                            let (error, within) = check.within(output, &def);
                            if !within {
                                // Within the tolerance, the regions changed
                                // (mitcad#4168): the touches the solve lost
                                // may keep them.
                                if level == 0
                                    && error <= refs::geometric_tolerance()
                                    && let Some(o) = output
                                {
                                    if touch {
                                        if crate::tracing() {
                                            let gaps: Vec<Option<f64>> = held
                                                .borrow()
                                                .iter()
                                                .map(|t| {
                                                    sketch::touches::gap(
                                                        t,
                                                        &o.solved.curves,
                                                        &o.solved.points,
                                                    )
                                                })
                                                .collect();
                                            eprintln!(
                                                "import:   the held touches lie apart by {gaps:?}"
                                            );
                                        }
                                    } else {
                                        // (The smooth joins are held
                                        // already.)
                                        let mut held = held.borrow_mut();
                                        for t in sketch::touches::lost(
                                            &touches,
                                            &o.solved.curves,
                                            &o.solved.points,
                                        ) {
                                            if !held.contains(&t) && !joins.contains(&t) {
                                                held.push(t);
                                            }
                                        }
                                    }
                                }
                                last = format!("the solved sketch moved by {error:.3e} mm");
                                if keep_derived && has_derived {
                                    derived_miss =
                                        Some(derived_miss.map_or(error, |m: f64| m.min(error)));
                                }
                                if crate::tracing() {
                                    eprintln!(
                                        "import: [{:.2}] {name:?}: sketch level {level}: {last}",
                                        crate::trace_clock()
                                    );
                                    trace_worst(&def, &parts.positions, output);
                                }
                                // What the file's positions do not keep.
                                let violated: Vec<String> = output
                                    .map(|o| {
                                        o.status()
                                            .stored_violations
                                            .iter()
                                            .filter_map(|v| match v {
                                                SolverItem::Constraint(k) => Some(k.to_string()),
                                                SolverItem::Fixed(_) => None,
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                self.undo_to(depth);
                                // (Pinned, nothing is made inactive: where
                                // the pinned points do not solve, the free
                                // curves are tried as before.)
                                if level == 0 && round == 0 && !violated.is_empty() && !pin {
                                    if crate::tracing() {
                                        eprintln!(
                                            "import:   not kept by the file's positions: {}",
                                            violated.join(", ")
                                        );
                                        for v in def["constraints"]
                                            .as_array()
                                            .into_iter()
                                            .chain(def["dimensions"].as_array())
                                            .flatten()
                                            .filter(|v| {
                                                v["id"].as_str().is_some_and(|id| {
                                                    violated.iter().any(|k| k == id)
                                                })
                                            })
                                        {
                                            eprintln!("import:     {v}");
                                        }
                                    }
                                    off = violated.into_iter().collect();
                                    continue;
                                }
                                break;
                            }
                            // Within, the regions kept, but curve ends the
                            // file keeps at one place parted (mitcad#5072):
                            // again with them held first.
                            if level == 0
                                && phase == 0
                                && let Some(o) = output
                            {
                                let parted: Vec<Value> = sketch::touches::lost(
                                    &touches,
                                    &o.solved.curves,
                                    &o.solved.points,
                                )
                                .into_iter()
                                .filter(sketch::touches::is_ends)
                                .collect();
                                if !parted.is_empty() {
                                    if crate::tracing() {
                                        eprintln!(
                                            "import:   {name:?}: curve ends the file keeps at \
                                             one place parted by the solve: {parted:?}"
                                        );
                                    }
                                    let mut held = held.borrow_mut();
                                    for t in parted {
                                        if !held.contains(&t) {
                                            held.push(t);
                                        }
                                    }
                                    ends_parted = true;
                                    parted_error = Some(error);
                                    self.undo_to(depth);
                                    break;
                                }
                            }
                            // The solve with those ends held moved the
                            // sketch farther than the first solve: the
                            // first is kept, as before (a hook's sketch whose
                            // six such ends held moved a point by 4.0e-3 mm,
                            // and a later extrusion's profile passed beside
                            // its target).
                            if touch
                                && as_before
                                && let Some(first) = parted_error
                                && error > first + sketch::touches::ENDS_MOVE
                            {
                                if crate::tracing() {
                                    eprintln!(
                                        "import:   {name:?}: with the curve ends held the solve \
                                         moved by {error:.3e} mm, the first by {first:.3e} mm: \
                                         the first kept"
                                    );
                                }
                                self.undo_to(depth);
                                break;
                            }
                            if crate::tracing() {
                                eprintln!(
                                    "import:   {name:?}: kept at level {level} (unlocked \
                                     {unlocked}, pinned {pin}, projections {project}, touches \
                                     {touch}): the solve moved by {error:.3e} mm"
                                );
                                trace_worst(&def, &parts.positions, output);
                            }
                            self.sketches.insert(
                                index,
                                SketchInfo {
                                    uid,
                                    ids: parts.ids.clone(),
                                    frame,
                                },
                            );
                            self.adopt(index, uid);
                            if !made_params.is_empty() {
                                let _ = self.doc.adopt_parameters(uid, &made_params);
                            }
                            if level == 2 {
                                notes.push(
                                    "no subset of its constraints and dimensions solves to the \
                                     file's geometry: all of them inactive, patterns and offsets \
                                     left out"
                                        .to_owned(),
                                );
                            } else if let Some(note) =
                                inactive::summary(&parts.constraints, &parts.dimensions, &off)
                            {
                                notes.push(note);
                            }
                            // Where the file's own positions break only
                            // constraints and dimensions that tie the sketch
                            // to projections of the model's edges (level 0,
                            // the projections made and locked, nothing else
                            // left out), the file's sketch does not follow
                            // the edges it is linked to: the sketch is the
                            // file's, those inactive as the file holds them,
                            // and nothing of it is missing (mitcad#3327).
                            let projected: std::collections::HashSet<String> = if project {
                                resolved
                                    .projections
                                    .iter()
                                    .flat_map(|p| p["entities"].as_array().into_iter().flatten())
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect()
                            } else {
                                Default::default()
                            };
                            let as_in_file = level == 0
                                && !unlocked
                                && !off.is_empty()
                                && off.iter().all(|id| {
                                    parts
                                        .constraints
                                        .iter()
                                        .chain(&parts.dimensions)
                                        .find(|v| v["id"] == id.as_str())
                                        .is_some_and(|v| {
                                            sketch::names_projected(v, &parts.entities, &projected)
                                        })
                                });
                            if as_in_file {
                                notes.push(
                                    "the file's own sketch does not follow the projected \
                                     geometry they tie it to"
                                        .to_owned(),
                                );
                            }
                            if error > SKETCH_TOLERANCE {
                                notes.push(format!(
                                    "solved within the geometric tolerance: points up to \
                                     {error:.1e} mm from the file's"
                                ));
                                if error > refs::EXACT {
                                    refs::note_deviation(error);
                                }
                            }
                            if unlocked {
                                notes.push(
                                    "reference curves not locked: their ends do not meet exactly"
                                        .to_owned(),
                                );
                            }
                            // (Curve ends held together, mitcad#5072, are
                            // such touches too.)
                            if touch {
                                notes.push(format!(
                                    "{} places where the file's sizes make curves touch held by \
                                     added constraints (inferred from the file's geometry), so \
                                     that its regions stay as the file has them",
                                    held.borrow().len()
                                ));
                            }
                            if !keep_derived {
                                notes.push(derived_left_out(derived_miss, derived_refused));
                                // Why the model refused it, in its own
                                // words, where no solve with it was made
                                // (mitcad#5533).
                                if let Some(why) = derived_refusal
                                    .as_deref()
                                    .filter(|_| derived_miss.is_none())
                                {
                                    notes.push(offset_joints::refusal_note(why));
                                }
                            }
                            // Patterns and offsets the file's own positions
                            // do not keep cannot be inactive: left out.
                            let groups = parts
                                .patterns
                                .iter()
                                .chain(&parts.offsets)
                                .filter(|v| v["id"].as_str().is_some_and(|id| off.contains(id)))
                                .count();
                            if level < 2 && groups > 0 {
                                notes.push(format!(
                                    "left out: {groups} patterns and offsets the file's own \
                                     positions do not keep"
                                ));
                            }
                            notes.extend(linked::notes(
                                parts.linked,
                                &resolved,
                                project,
                                target.is_some(),
                                snapped.moved,
                                snapped.left,
                            ));
                            if !parts.dropped.is_empty() {
                                notes.push(format!("left out: {}", summarize(&parts.dropped)));
                            }
                            // Its own curves that leave its plane (mitcad#4223):
                            // a 3D sketch, its points off the plane where the
                            // file has them; else the planar sketch, which
                            // flattens them.
                            let heights = sketch::lift::lifted_points(detail, &parts.ids);
                            let mut flattened = false;
                            if !heights.is_empty() {
                                self.edited_in_trial();
                                match self.lift_sketch(uid, &heights, &parts) {
                                    Ok(()) => notes.push(format!(
                                        "a 3D sketch: {} of its points off its plane where the \
                                         file has them",
                                        heights.len()
                                    )),
                                    Err(e) => {
                                        flattened = true;
                                        if crate::tracing() {
                                            eprintln!("import: {name:?}: not a 3D sketch: {e}");
                                        }
                                        notes.push(
                                            "its curves that leave its plane flattened into it: \
                                             it did not solve as a 3D sketch where the file has \
                                             them"
                                                .to_owned(),
                                        );
                                    }
                                }
                            }
                            let partial = level > 0
                                || !keep_derived
                                || (!off.is_empty() && !as_in_file)
                                || !parts.dropped.is_empty()
                                || flattened;
                            let outcome = if partial {
                                Outcome::Partial
                            } else {
                                Outcome::Parametric
                            };
                            return Ok((uid, outcome, notes.join("; ")));
                        }
                        Err(e) => {
                            if crate::tracing() {
                                eprintln!(
                                    "import: [{:.2}] {name:?}: sketch level {level}: {e}",
                                    crate::trace_clock()
                                );
                            }
                            if keep_derived && has_derived {
                                derived_refused = true;
                                if derived_refusal.is_none() {
                                    derived_refusal = Some(e.clone());
                                }
                            }
                            last = e;
                            break;
                        }
                    }
                }
            }
        }
        // Not the plane made for it either.
        self.undo_to(start);
        Err(last)
    }

    /// Adds a sketch definition: without its driven dimensions' references
    /// where the model refuses a file's parameter as one (a feature before
    /// the sketch uses it; the dimensions get their own, mitcad#250), and
    /// without its texts' text parameters where the model refuses one (the
    /// texts keep the file's strings, mitcad#664).
    fn add_sketch_def(&mut self, def: &Value, name: Option<&str>) -> Result<FeatureUid, String> {
        let added = match self.add(def, name) {
            Err(_) if sketch::has_references(def) => {
                self.add(&sketch::without_references(def), name)
            }
            other => other,
        };
        match added {
            Err(_) if def.get("text_values").is_some() => {
                let plain = sketch::without_text_values(def);
                match self.add(&plain, name) {
                    Err(_) if sketch::has_references(&plain) => {
                        self.add(&sketch::without_references(&plain), name)
                    }
                    other => other,
                }
            }
            other => other,
        }
    }

    /// Adds a sketch definition, checks that it solves to the file's
    /// geometry and takes it back (mitcad#721): Some with the inactive
    /// constraints and dimensions its solution does not meet when it does,
    /// None when it does not.
    fn sketch_attempt(
        &mut self,
        def: &Value,
        name: Option<&str>,
        check: &SketchCheck<'_>,
    ) -> Option<Vec<String>> {
        let depth = self.doc.undo_depth();
        let result = self.add_sketch_def(def, name).ok().and_then(|uid| {
            let output = self.doc.sketch_output(uid);
            check.within(output, def).1.then(|| {
                output
                    .map(|o| {
                        o.status()
                            .unmet_inactive
                            .iter()
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default()
            })
        });
        self.undo_to(depth);
        result
    }

    /// The curves of the edges of the replay's bodies (of a component's
    /// bodies when given), in model space.
    fn replay_edges(
        &self,
        component: Option<mitcad_model::ComponentUid>,
    ) -> Vec<mitcad_model::datum::CurveGeometry> {
        let kernel = self.doc.kernel();
        let mut out = Vec::new();
        for body in crate::body_scope::bodies(self.doc) {
            if component.is_some_and(|c| self.doc.body_component(body.uid) != Some(c)) {
                continue;
            }
            crate::tick();
            if let Ok(curves) = kernel.edge_geometries(body.shape) {
                out.extend(curves.into_iter().map(|(_, curve)| curve));
            }
        }
        out
    }

    /// Creates the parameters a sketch's offsets need (the magnitude of a
    /// negative distance parameter, shared by the offset's dimensions and
    /// record) and puts their names in place of the placeholders. Returns
    /// their names, for the sketch to adopt.
    fn offset_params(&mut self, parts: &mut sketch::SketchParts) -> Vec<String> {
        let mut made = Vec::new();
        for (placeholder, suggested, expression) in std::mem::take(&mut parts.new_params) {
            let name = (0..)
                .map(|i| {
                    if i == 0 {
                        suggested.clone()
                    } else {
                        format!("{suggested}_{i}")
                    }
                })
                .find(|n| self.doc.parameters().find(n).is_none())
                .expect("a free name");
            let comment = format!("offset distance, {expression}");
            let text = match self
                .doc
                .add_parameter_expression(&name, &expression, None, &comment)
            {
                Ok(()) => {
                    made.push(name.clone());
                    name
                }
                // Each value its own expression.
                Err(_) => expression,
            };
            for v in parts
                .dimensions
                .iter_mut()
                .chain(parts.offsets.iter_mut())
                .chain(parts.patterns.iter_mut())
            {
                replace_text(v, &placeholder, &text);
            }
        }
        if !made.is_empty() {
            // (Parameters of the design, which a trial takes back.)
            self.edited_in_trial();
        }
        made
    }

    /// The plane of a sketch as the definition's `plane`, with that plane's
    /// frame: an origin plane, an imported construction plane, a planar
    /// face of the replay, or a fixed construction plane made for it. A
    /// copy in another component's coordinates takes planes of that
    /// component only: one of its faces, else a fixed plane (its origin
    /// planes when it is placed as the sketch's own component). So does a
    /// sketch whose component the decoder gives (`owned`, mitcad#37): the
    /// faces of other components are in their own coordinates.
    /// The curves of the edges of the face a sketch lies on (`plane`, a
    /// face of a body of the item's component), in the sketch's
    /// coordinates (`frame`): lines, and circles in the sketch's plane.
    fn face_carriers(&self, plane: &Value, frame: &SketchFrame) -> Vec<sketch::edges::Carrier> {
        use sketch::edges::Carrier;
        let (Some(face), Some(body)) = (
            plane["face"]
                .as_str()
                .and_then(|f| f.parse::<FaceName>().ok()),
            plane["body"]
                .as_str()
                .and_then(|b| b.parse::<BodyUid>().ok()),
        ) else {
            return Vec::new();
        };
        if self.doc.body_component(body) != Some(self.component) {
            return Vec::new();
        }
        let Some(shape) = crate::body_scope::shape(self.doc, body) else {
            return Vec::new();
        };
        let Ok(curves) = self
            .doc
            .kernel()
            .curves_of(shape, &mitcad_model::TopoName::Face(face))
        else {
            return Vec::new();
        };
        let normal = geom::normal(frame);
        let to2 = |p: [f64; 3]| {
            let d = geom::sub(p, frame.origin);
            [geom::dot(d, frame.x_axis), geom::dot(d, frame.y_axis)]
        };
        let mut out = Vec::new();
        for c in curves {
            match c {
                mitcad_model::Curve3::Line { start, end } => {
                    let (a, b) = (to2(start), to2(end));
                    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
                    if length > 1e-9 {
                        out.push(Carrier::Line {
                            point: a,
                            direction: [(b[0] - a[0]) / length, (b[1] - a[1]) / length],
                        });
                    }
                }
                mitcad_model::Curve3::Conic {
                    center,
                    normal: n,
                    major,
                    minor,
                    ..
                } if (major - minor).abs() <= 1e-12 * major.max(1.0)
                    && geom::dot(n, normal).abs() > 1.0 - 1e-12 =>
                {
                    out.push(Carrier::Circle {
                        center: to2(center),
                        radius: major,
                    });
                }
                _ => {}
            }
        }
        out
    }

    /// From the root's coordinates into the item's component's, for a
    /// sketch of item `index` that the decoder gives the root component as
    /// its owner and the features using it put into another component
    /// (`components::assign_items`): the inverse of where that component
    /// is placed at the sketch's first user (its first occurrence, the
    /// file's captured positions, as a copy of a root sketch is moved,
    /// mitcad#86). None for a copy (already moved), a sketch of another
    /// owner, one that stays in the root, or a component placed where the
    /// root is.
    fn root_sketch_placement(&self, index: i64, copy: Option<&Transform>) -> Option<Transform> {
        if copy.is_some() || self.component == ComponentUid::ROOT {
            return None;
        }
        let at = self.components.in_root_at(index)?;
        let placed = self.original_placement_at(self.component, at)?;
        (!placed.is_identity()).then(|| inverse(&placed))
    }

    /// The plane of a sketch (see above). Where several faces lie in the
    /// plane (a face split in two by a groove), the one through
    /// `face_point` (the file's record of the face the sketch is drawn on)
    /// is taken (mitcad#4081). A sketch drawn on a profile of another
    /// sketch takes that sketch's plane where both are in the item's
    /// component.
    #[allow(clippy::too_many_arguments)]
    fn sketch_plane(
        &mut self,
        detail: &SketchDetail,
        frame: &SketchFrame,
        name: Option<&str>,
        copy: Option<&Transform>,
        owned: bool,
        in_root: bool,
        points: &[(u32, [f64; 2])],
        face_point: Option<linked::FacePoint>,
        face_owner: &linked::FaceOwner,
    ) -> Result<SketchPlaneChoice, String> {
        let moved = copy.is_some_and(|t| !t.is_identity());
        let component = (copy.is_some() || owned).then_some(self.component);
        if crate::tracing() {
            let kind = match &detail.reference_plane {
                Some(Reference::Face(fp)) => format!(
                    "a face (point {:?}, {})",
                    fp.point_on_face,
                    fp.f3d.as_ref().map_or("no names", |_| "by its names")
                ),
                Some(Reference::Profile(p)) => {
                    format!("a profile of item {:?}", p.sketch_timeline_index.flatten())
                }
                Some(Reference::ConstructionPlane(_)) => "a construction plane".to_owned(),
                Some(_) => "another reference".to_owned(),
                None => "none".to_owned(),
            };
            eprintln!("import:   the sketch's plane in the file: {kind}");
        }
        if copy.is_none()
            && let Some(Reference::Profile(p)) = &detail.reference_plane
            && let Some(choice) = p
                .sketch_timeline_index
                .flatten()
                .and_then(|i| self.profile_sketch_plane(i, frame))
        {
            return Ok(choice);
        }
        if let Some(Reference::ConstructionPlane(c)) = &detail.reference_plane
            && !moved
        {
            let origin = c.origin.clone().flatten();
            let plane = match origin.as_deref() {
                Some("XY") => Some((SketchPlane::Xy, "xy")),
                Some("XZ") => Some((SketchPlane::Xz, "xz")),
                Some("YZ") => Some((SketchPlane::Yz, "yz")),
                _ => None,
            };
            if let Some((plane, text)) = plane {
                let f = plane.origin_frame().expect("an origin plane");
                return Ok((json!(text), None, f, Vec::new()));
            }
            if let Some(uid) = c
                .timeline_index
                .flatten()
                .and_then(|i| self.features.get(&i))
                .copied()
                && let Some(Datum::Plane(p)) = self.doc.datum(uid)
                && component.is_none_or(|c| self.doc.feature(uid).map(|f| f.component) == Some(c))
            {
                return Ok((json!(uid.to_string()), None, p.frame(), Vec::new()));
            }
        }
        // A planar face of the replay in the sketch's plane. The faces are
        // in their own components' coordinates, the frame of a sketch of
        // the root (`in_root`) in the item's component's: a face of another
        // component is taken here only where that component lies where the
        // item's does (mitcad#4300: a
        // sketch of the root on a sheet of a component placed 1 mm away,
        // in its plane, was put on that face with the root's coordinates,
        // and the cuts of its holes in three components came 1 mm off); one
        // placed apart is found through its occurrence below.
        let normal = geom::normal(frame);
        let mut placed_apart = false;
        let mut faces: Vec<_> = refs::planar_faces(self.doc)
            .into_iter()
            .filter(|(b, _, p)| {
                if !geom::coplanar(frame, p.origin, p.normal, 1e-4) {
                    return false;
                }
                let of = self.doc.body_component(*b);
                match component {
                    Some(c) => of == Some(c),
                    // (Where the file gives no owner, the item's component
                    // may be a guess, and the frame then in the face's.)
                    None if !in_root => true,
                    None => {
                        let alike = of.is_none_or(|c| self.placed_alike(c));
                        placed_apart |= !alike;
                        alike
                    }
                }
            })
            .collect();
        // A sketch on a face looks along the face's outward normal; of the
        // faces it may look along, the one through the file's face point
        // first (mitcad#4081).
        faces.sort_by_cached_key(|(body, face, p)| {
            // (The face's body is in the coordinates of the item's
            // component, as the frame is.)
            let through = face_point.is_some_and(|at| {
                let (linked::FacePoint::OnBody(p) | linked::FacePoint::InFrame(p)) = at;
                self.through_face(*body, face, p)
            });
            (geom::dot(p.normal, normal) < 0.0, !through)
        });
        if let Some((body, face, p)) = faces.first() {
            let f = SketchPlane::face_frame(p.origin, p.normal);
            return Ok((
                json!({"face": face.to_string(), "body": body.to_string()}),
                None,
                f,
                Vec::new(),
            ));
        }
        // A planar face of another component, through its occurrence
        // (mitcad#225): the one the file's reference of the face is in where
        // the reference names it (`_f3d.context`, mitcad#4313); also for an
        // item whose owner the file does not give, where a face of a
        // component placed apart lay in the frame's plane in its own
        // coordinates (mitcad#4300).
        let occurrences: Vec<Vec<OccurrenceUid>> = match &detail.reference_plane {
            Some(Reference::Face(fp)) => fp
                .f3d
                .as_ref()
                .and_then(|f| f.object_id)
                .and_then(|o| self.focus_paths.get(&o))
                .map(|hits| hits.iter().map(|(_, path)| path.clone()).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        if (owned || placed_apart)
            && copy.is_none()
            && let Some((plane, link, f, note)) =
                self.linked_face_plane(frame, points, face_point, &occurrences, face_owner)
        {
            return Ok((plane, Some(link), f, vec![note]));
        }
        // A fixed construction plane in the sketch's place.
        let def = json!({"type": "construction_plane", "definition": {"type": "fixed",
            "origin": frame.origin, "x_axis": frame.x_axis, "y_axis": frame.y_axis}});
        let plane_name = name.map(|n| format!("{n} plane"));
        let uid = self.add(&def, plane_name.as_deref())?;
        // Hidden (mitcad#2704): the file has no such plane, the sketch lies
        // on a face or a plane it does not show (a copy of a sketch on
        // another component's origin plane, the gears of a reported
        // package). Shown by default, these planes filled the view.
        match self.doc.set_feature_visible(uid, false) {
            Ok(()) => self.report.light_bulbs.carrier_planes += 1,
            Err(_) => self
                .report
                .warnings
                .push("a plane made to carry a sketch could not be hidden".to_owned()),
        }
        let f = match self.doc.datum(uid) {
            Some(Datum::Plane(p)) => p.frame(),
            _ => *frame,
        };
        Ok((
            json!(uid.to_string()),
            None,
            f,
            vec![format!("on a fixed plane {uid} (its face was not found)")],
        ))
    }

    /// The plane of the sketch of timeline item `index`, for a sketch with
    /// `frame` drawn on one of its profiles (the file's `referencePlane` of
    /// kind `profile`, mitcad#4081): that sketch's `plane` and
    /// `plane_link` as its definition has them (a face, perhaps of another
    /// component through its occurrence, a construction plane or an origin
    /// plane), so the two move together, with the plane's frame and an
    /// import note. MitCad has no plane of a profile of its own: a profile
    /// lies in its sketch's plane. None unless that sketch is one of the
    /// item's component whose plane is the plane of `frame`, facing the
    /// same way.
    fn profile_sketch_plane(&self, index: i64, frame: &SketchFrame) -> Option<SketchPlaneChoice> {
        let found = self.profile_sketch_plane_or_why(index, frame);
        if crate::tracing()
            && let Err(why) = &found
        {
            eprintln!("import:   not on the plane of item {index}, whose profile it is on: {why}");
        }
        found.ok()
    }

    /// [`Importer::profile_sketch_plane`], or why not.
    fn profile_sketch_plane_or_why(
        &self,
        index: i64,
        frame: &SketchFrame,
    ) -> Result<SketchPlaneChoice, String> {
        let uid = self.sketches.get(&index).ok_or("not imported")?.uid;
        let entry = self.doc.feature(uid).ok_or("its feature is gone")?;
        if entry.component != self.component {
            return Err("a sketch of another component".to_owned());
        }
        let f = self
            .doc
            .sketch_output(uid)
            .ok_or("not a sketch that evaluated")?
            .plane;
        let n = geom::normal(&f);
        if !geom::coplanar(frame, f.origin, n, linked::IN_PLANE) {
            return Err(format!(
                "its plane is not this sketch's ({:.2e} mm off)",
                geom::dot(geom::sub(f.origin, frame.origin), geom::normal(frame))
            ));
        }
        if geom::dot(n, geom::normal(frame)) <= 0.0 {
            return Err("its plane faces the other way".to_owned());
        }
        let params = self.doc.parameters();
        let def = entry
            .def
            .map_params(&mut |_, id| Ok::<_, ()>(params.name(*id)))
            .map_err(|()| "its definition does not read".to_owned())?;
        let def = serde_json::to_value(&def).map_err(|e| e.to_string())?;
        if def["type"] != "sketch" {
            return Err("not a sketch".to_owned());
        }
        Ok((
            def.get("plane").ok_or("no plane")?.clone(),
            def.get("plane_link").cloned(),
            f,
            vec!["on the plane of the sketch whose profile it is drawn on".to_owned()],
        ))
    }

    // Construction geometry.

    /// Construction geometry: parametric where the dump tells what it is
    /// measured from, else fixed in place (notes starting "a fixed").
    pub(crate) fn translate_datum(
        &mut self,
        item: &TimelineItem,
    ) -> Result<Vec<Candidate>, String> {
        let detail = match &item.detail {
            Some(Detail::ConstructionPlane(d)) => d,
            Some(Detail::ConstructionPoint(p)) => return self.point_datum(item, p),
            Some(Detail::ConstructionAxis(a)) => return self.axis_datum(item, a),
            _ => {
                return self.fixed_datum(item).map(|c| vec![c]);
            }
        };
        let geometry = detail.geometry.clone().unwrap_or_default();
        let (Some(origin), Some(normal)) = (geometry.origin, geometry.normal) else {
            return Err("the plane's geometry was not decoded".to_owned());
        };
        let origin = mm3(origin);
        let normal = geom::unit(normal).ok_or("a plane without a normal")?;
        let mut candidates = Vec::new();
        // Candidates after the first that read the file's definition: the
        // negated offsets, the first plane about another component's origin
        // axis (below).
        let mut opposed: Vec<usize> = Vec::new();
        if let Some(def) = &detail.definition
            && def.definition_type.as_deref() == Some("ConstructionPlaneOffsetDefinition")
            && let Some(offset) = self.value(&def.offset)
        {
            let d = param(&def.offset)
                .and_then(|p| p.value)
                .map(mm)
                .unwrap_or(0.0);
            for base in self.offset_bases(def, origin, normal, d) {
                candidates.push(Candidate::new(json!({"type": "construction_plane",
                    "definition": {"type": "offset", "plane": base, "distance": offset}})));
            }
            // The other way along the base's normal, after it: an `.ipt`
            // work plane's offset runs along its own normal, MitCad's along
            // its base's, so where the two normals oppose, the offset
            // negated is the file's definition, read (a work plane offset
            // 40 mm from the XY plane lying 40 mm under it, its normal down,
            // and the planes offset from it, mitcad#2878). The place the
            // file stores chooses; the parameter keeps driving the offset.
            if d != 0.0 {
                let negated = match &offset {
                    Value::String(s) => json!(format!("-({s})")),
                    v => json!(-v.as_f64().unwrap_or(0.0)),
                };
                for base in self.offset_bases(def, origin, normal, -d) {
                    if self
                        .base_normal(&base)
                        .is_some_and(|n| geom::dot(n, normal) < -0.5)
                    {
                        opposed.push(candidates.len());
                    }
                    candidates.push(Candidate::new(json!({"type": "construction_plane",
                        "definition": {"type": "offset", "plane": base, "distance": negated}})));
                }
            }
        }
        // Mid planes and planes at an angle (the `.ipt` import's): each
        // pairing of the planes and lines they may be measured from, an
        // angle either way round; `datum_item` keeps the one in the
        // plane's place.
        let entity = |key: &str| {
            detail
                .definition
                .as_ref()
                .and_then(|d| d.other.get(key))
                .and_then(Value::as_object)
                .map(|m| Reference::from_map(m.clone()))
        };
        match detail
            .definition
            .as_ref()
            .and_then(|d| d.definition_type.as_deref())
        {
            Some("ConstructionPlaneMidplaneDefinition") => {
                let (e1, e2) = (entity("planarEntityOne"), entity("planarEntityTwo"));
                let one = self.plane_options(e1.as_ref());
                let two = self.plane_options(e2.as_ref());
                // One plane a sketch's the file no longer has (mitcad#4227):
                // the planes of the replay where the other one mirrored
                // about the file's plane lies.
                let pairs: Vec<(Value, Value)> = match (
                    deleted_sketch_planes::of_deleted_sketch(e1.as_ref()),
                    deleted_sketch_planes::of_deleted_sketch(e2.as_ref()),
                ) {
                    (false, true) => self.deleted_sketch_mid_planes(&one, origin, normal, true),
                    (true, false) => self.deleted_sketch_mid_planes(&two, origin, normal, false),
                    _ => one
                        .iter()
                        .flat_map(|a| two.iter().map(move |b| (a.clone(), b.clone())))
                        .collect(),
                };
                for (a, b) in &pairs {
                    candidates.push(Candidate::new(json!({"type": "construction_plane",
                        "definition": {"type": "midplane", "plane1": a, "plane2": b}})));
                }
            }
            Some("ConstructionPlaneAtAngleDefinition") => {
                let def = detail.definition.as_ref().expect("matched");
                let mut planes = self.plane_options(def.planar_entity.as_ref());
                // Without a plane in the file's inputs (mitcad#178): the
                // origin planes, each checked against the file's plane.
                if def.planar_entity.is_none() {
                    planes.extend(["xy", "xz", "yz"].map(|p| json!(p)));
                }
                let linear = entity("linearEntity");
                // A cylindrical or conical face as its line: a plane
                // tangent to it, turned about its axis (mitcad#178).
                let tangent = match &linear {
                    Some(Reference::Face(fp)) => fp
                        .geometry
                        .as_ref()
                        .and_then(|g| g.geometry_type.as_deref())
                        .is_some_and(|t| matches!(t, "Cylinder" | "Cone")),
                    _ => false,
                };
                let lines = self.axis_options(linear.as_ref());
                if let Some(angle) = self.value(&def.angle) {
                    let negated = match &angle {
                        Value::String(s) => json!(format!("-({s})")),
                        v => json!(-v.as_f64().unwrap_or(0.0)),
                    };
                    let mut angles = vec![angle.clone(), negated.clone()];
                    // A tangent plane touches the face on either side.
                    if tangent {
                        for a in [&angle, &negated] {
                            angles.push(match a {
                                Value::String(s) => json!(format!("({s}) + 180 deg")),
                                v => json!(v.as_f64().unwrap_or(0.0) + std::f64::consts::PI),
                            });
                        }
                    }
                    for line in &lines {
                        for plane in &planes {
                            for a in &angles {
                                let d = if tangent {
                                    json!({"type": "tangent", "face": line, "angle": a,
                                           "plane": plane})
                                } else {
                                    json!({"type": "angle", "line": line, "angle": a,
                                           "plane": plane})
                                };
                                candidates.push(Candidate::new(
                                    json!({"type": "construction_plane", "definition": d}),
                                ));
                            }
                        }
                    }
                }
                // About another component's origin axis (mitcad#5112: the
                // root's Y axis, picked in the assembly in a component
                // placed turned): that axis and that component's origin
                // planes through the occurrences that place both. Tried
                // after the item's own origin planes, the first in the
                // file's place kept: where the own ones lie there (the
                // components' origins coincide, or the item is in a copy of
                // the axis's component), the plane takes no links, whose
                // placements would make it evaluate again at every move.
                let linked = linear
                    .as_ref()
                    .and_then(|l| self.foreign_origin(l))
                    .filter(|_| def.planar_entity.is_none() && !tangent);
                if let (Some((axis, link)), Some(angle)) = (linked, self.value(&def.angle)) {
                    let negated = match &angle {
                        Value::String(s) => json!(format!("-({s})")),
                        v => json!(-v.as_f64().unwrap_or(0.0)),
                    };
                    // The file's reading, as the first own one is.
                    opposed.push(candidates.len());
                    for plane in ["xy", "xz", "yz"] {
                        for a in [&angle, &negated] {
                            candidates.push(Candidate::new(json!({"type": "construction_plane",
                                "definition": {"type": "angle", "line": axis, "angle": a,
                                               "plane": plane},
                                "origin_links": {axis.as_str(): link, plane: link}})));
                        }
                    }
                }
            }
            // Normal to a path at a fraction of its length from the start
            // of its first edge (mitcad#178): the edges in the file's order
            // and the other way round.
            Some("ConstructionPlaneDistanceOnPathDefinition") => {
                let def = detail.definition.as_ref().expect("matched");
                let entities: Vec<Reference> = def
                    .other
                    .get("pathEntities")
                    .and_then(Value::as_array)
                    .map(|v| {
                        v.iter()
                            .filter_map(|e| e.as_object().map(|m| Reference::from_map(m.clone())))
                            .collect()
                    })
                    .unwrap_or_default();
                // A length along the path where the parameter has a unit,
                // else a fraction of it.
                let physical = param(&def.distance)
                    .and_then(|p| p.unit.clone())
                    .is_some_and(|u| !u.is_empty());
                let mut paths = Vec::new();
                if let [e @ Reference::SketchEntity(_)] = &entities[..]
                    && let Some(curve) = self.pattern_axis(e)
                {
                    paths.push((curve, false));
                }
                // Several curves of one sketch, joined end to end: in the
                // file's order, which the path starts from.
                if entities.len() > 1
                    && let Some(path) = self.sketch_curves_path(&entities)
                {
                    paths.push((path, false));
                }
                let edges: Option<Vec<(String, String)>> = entities
                    .iter()
                    .map(|e| match e {
                        Reference::Edge(fp) => refs::resolve_edge(self.doc, fp)
                            .map(|(b, e)| (b.to_string(), e.to_string())),
                        _ => None,
                    })
                    .collect();
                if let Some(edges) = edges
                    && let Some(body) = edges.first().map(|e| e.0.clone())
                    && edges.iter().all(|e| e.0 == body)
                {
                    let names: Vec<&String> = edges.iter().map(|e| &e.1).collect();
                    let reversed: Vec<&String> = names.iter().rev().copied().collect();
                    paths.push((json!({"body": body, "edges": names}), false));
                    paths.push((json!({"body": body, "edges": reversed}), true));
                }
                if let Some(f) = self.value(&def.distance) {
                    // From the other end too (the path's direction is
                    // MitCad's own); kept only where the plane is the file's.
                    let other = match (&f, physical) {
                        (_, true) => None,
                        (Value::String(s), false) => Some(json!(format!("1 - ({s})"))),
                        (v, false) => Some(json!(1.0 - v.as_f64().unwrap_or(0.0))),
                    };
                    for (path, reversed) in &paths {
                        let ds: Vec<&Value> = if *reversed {
                            other.iter().collect()
                        } else {
                            std::iter::once(&f).chain(other.iter()).collect()
                        };
                        for d in ds {
                            candidates.push(Candidate::new(json!({"type": "construction_plane",
                                "definition": {"type": "along_path", "path": path,
                                               "distance": d, "physical": physical}})));
                        }
                    }
                }
            }
            // Planes through points and lines (the `.ipt` import's): each
            // pairing of what they may be, the lines either way round.
            Some("ConstructionPlaneThreePointsDefinition") => {
                let p = |k: &str| self.point_options(entity(k).as_ref());
                let (a, b, c) = (
                    p("pointEntityOne"),
                    p("pointEntityTwo"),
                    p("pointEntityThree"),
                );
                if crate::tracing() && (a.is_empty() || b.is_empty() || c.is_empty()) {
                    eprintln!(
                        "import: a plane through three points: {} {} {} candidate points of the \
                         three entities",
                        a.len(),
                        b.len(),
                        c.len()
                    );
                }
                for x in &a {
                    for y in &b {
                        for z in &c {
                            candidates.push(Candidate::new(json!({"type": "construction_plane",
                                "definition": {"type": "three_points", "point1": x,
                                               "point2": y, "point3": z}})));
                        }
                    }
                }
            }
            Some("ConstructionPlaneTwoEdgesDefinition") => {
                let one = self.axis_options(entity("linearEntityOne").as_ref());
                let two = self.axis_options(entity("linearEntityTwo").as_ref());
                for (a, b) in one.iter().flat_map(|a| two.iter().map(move |b| (a, b))) {
                    for (l1, l2) in [(a, b), (b, a)] {
                        candidates.push(Candidate::new(json!({"type": "construction_plane",
                            "definition": {"type": "two_edges", "line1": l1, "line2": l2}})));
                    }
                }
            }
            Some("ConstructionPlaneLineAndPointDefinition") => {
                let lines = self.axis_options(entity("linearEntity").as_ref());
                let points = self.point_options(entity("pointEntity").as_ref());
                for line in &lines {
                    for point in &points {
                        candidates.push(Candidate::new(json!({"type": "construction_plane",
                            "definition": {"type": "edge_and_point", "line": line,
                                           "point": point}})));
                    }
                }
            }
            Some("ConstructionPlaneNormalToLineDefinition") => {
                // Normal to the line where it is nearest to the point: the
                // line as a straight path about that place.
                let line = match entity("linearEntity") {
                    Some(Reference::ConstructionAxis(c)) => {
                        match c.origin.clone().flatten().as_deref() {
                            Some("X") => Some(([0.0; 3], [1.0, 0.0, 0.0])),
                            Some("Y") => Some(([0.0; 3], [0.0, 1.0, 0.0])),
                            Some("Z") => Some(([0.0; 3], [0.0, 0.0, 1.0])),
                            _ => c
                                .geometry
                                .as_ref()
                                .and_then(|g| Some((mm3(g.origin?), geom::unit(g.direction?)?))),
                        }
                    }
                    _ => None,
                };
                if let Some((o, v)) = line {
                    let at = geom::add(o, geom::scale(v, geom::dot(geom::sub(origin, o), v)));
                    let path = json!({"start": geom::sub(at, geom::scale(v, 100.0)),
                                      "end": geom::add(at, geom::scale(v, 100.0))});
                    for point in self.point_options(entity("pointEntity").as_ref()) {
                        candidates.push(Candidate::new(json!({"type": "construction_plane",
                            "definition": {"type": "normal_at_point", "path": path,
                                           "point": point}})));
                    }
                }
            }
            // The plane tangent to a face at a vertex or point (mitcad#186).
            Some("ConstructionPlaneTangentAtPointDefinition") => {
                let faces = self.axis_options(entity("tangentFace").as_ref());
                let points = self.point_options(entity("pointEntity").as_ref());
                for face in &faces {
                    for point in &points {
                        candidates.push(Candidate::new(json!({"type": "construction_plane",
                            "definition": {"type": "tangent_at_point", "face": face,
                                           "point": point}})));
                    }
                }
            }
            // Parallel to a plane, through a vertex or point (mitcad#186).
            Some("ConstructionPlaneOffsetThroughPointDefinition") => {
                let def = detail.definition.as_ref().expect("matched");
                let planes = self.plane_options(def.planar_entity.as_ref());
                let points = self.point_options(entity("point").as_ref());
                for plane in &planes {
                    for point in &points {
                        candidates.push(Candidate::new(json!({"type": "construction_plane",
                            "definition": {"type": "offset_through_point", "plane": plane,
                                           "point": point}})));
                    }
                }
            }
            // A tangent plane with the plane its angle is measured from
            // stored (mitcad#186); the angle as stored first, then the
            // other ways round a cylinder it can touch.
            Some("ConstructionPlaneTangentDefinition") => {
                let def = detail.definition.as_ref().expect("matched");
                let faces = self.axis_options(entity("tangentFace").as_ref());
                let mut planes = self.plane_options(def.planar_entity.as_ref());
                // Without a plane in the file's inputs: the origin planes,
                // each checked against the file's plane.
                if def.planar_entity.is_none() {
                    planes.extend(["xy", "xz", "yz"].map(|p| json!(p)));
                }
                if let Some(angle) = self.value(&def.angle) {
                    let negated = match &angle {
                        Value::String(s) => json!(format!("-({s})")),
                        v => json!(-v.as_f64().unwrap_or(0.0)),
                    };
                    let mut angles = vec![angle.clone(), negated.clone()];
                    for a in [&angle, &negated] {
                        angles.push(match a {
                            Value::String(s) => json!(format!("({s}) + 180 deg")),
                            v => json!(v.as_f64().unwrap_or(0.0) + std::f64::consts::PI),
                        });
                    }
                    for face in &faces {
                        for plane in &planes {
                            for a in &angles {
                                candidates.push(Candidate::new(
                                    json!({"type": "construction_plane",
                                    "definition": {"type": "tangent", "face": face, "angle": a,
                                                   "plane": plane}}),
                                ));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        // What was read (mitcad#186): the first reading of a definition
        // whose entities the file names; the others are guesses.
        let direct = detail.definition.as_ref().is_some_and(direct_entities);
        for (k, c) in candidates.iter_mut().enumerate() {
            c.input_provenance = if direct && (k == 0 || opposed.contains(&k)) {
                InputProvenance::Read
            } else {
                InputProvenance::Inferred
            };
        }
        if crate::tracing() && candidates.is_empty() {
            // What the file defines a plane by that gave no definition but
            // the fixed one (mitcad#3988).
            let text = serde_json::to_string(&detail.definition).unwrap_or_default();
            eprintln!(
                "import: {}: no definition from the file's {}",
                item.name().unwrap_or("a plane"),
                text.chars().take(2000).collect::<String>()
            );
        }
        let x = geometry
            .u_direction
            .and_then(geom::unit)
            .unwrap_or_else(|| default_x(normal));
        let y = geom::cross(normal, x);
        candidates.push(
            Candidate::new(
                json!({"type": "construction_plane", "definition": {"type": "fixed",
                "origin": origin, "x_axis": x, "y_axis": y}}),
            )
            .with_note("a fixed plane"),
        );
        Ok(candidates)
    }

    /// Curves of one imported sketch as a path (`{"sketch", "curves"}`),
    /// in the order given; None when one is not a curve of an imported
    /// sketch or they are of several sketches.
    fn sketch_curves_path(&self, entities: &[Reference]) -> Option<Value> {
        let mut sketch = None;
        let mut curves = Vec::new();
        for e in entities {
            let Reference::SketchEntity(e) = e else {
                return None;
            };
            let s = self.sketches.get(&e.sketch_timeline_index.flatten()?)?;
            if sketch.is_some_and(|u| u != s.uid) {
                return None;
            }
            sketch = Some(s.uid);
            curves.push(s.ids.get(&e.id.clone().flatten()?)?.clone());
        }
        Some(json!({"sketch": sketch?.to_string(), "curves": curves}))
    }

    /// A plane reference as the planes it may be: an origin plane, an
    /// imported construction plane, a face it names, or by its geometry
    /// the origin planes and planar faces in it, else that plane fixed.
    pub fn plane_options(&self, r: Option<&Reference>) -> Vec<Value> {
        let mut out = Vec::new();
        let Some(r) = r else {
            return out;
        };
        if let Reference::ConstructionPlane(c) = r
            && c.origin.clone().flatten().is_none()
            && c.timeline_index.flatten().is_none()
            && let Some(g) = &c.geometry
            && let (Some(o), Some(n)) = (g.origin, g.normal.and_then(geom::unit))
        {
            let o = mm3(o);
            let on = |p: [f64; 3], m: [f64; 3]| {
                geom::norm(geom::cross(n, m)) < 1e-9 && geom::dot(geom::sub(p, o), n).abs() < 1e-4
            };
            for (text, axis) in [("xy", 2), ("xz", 1), ("yz", 0)] {
                let mut m = [0.0; 3];
                m[axis] = 1.0;
                if on([0.0; 3], m) {
                    out.push(json!(text));
                }
            }
            for (body, face, p) in refs::planar_faces(self.doc) {
                if on(p.origin, p.normal) {
                    out.push(json!({"body": body.to_string(), "face": face.to_string()}));
                }
            }
        }
        out.extend(self.plane_ref(r));
        out
    }

    /// The edge, sketch line or face of a datum's definition (mitcad#186):
    /// [`Self::axis_options`], with a closed edge found on its circle where
    /// the replay's seam is elsewhere ([`refs::resolve_datum_edge`]).
    fn entity_options(&self, r: Option<&Reference>) -> Vec<Value> {
        match r {
            Some(Reference::Edge(fp)) => refs::resolve_datum_edge(self.doc, fp)
                .map(|(body, edge)| json!({"body": body.to_string(), "edge": edge.to_string()}))
                .into_iter()
                .collect(),
            r => self.axis_options(r),
        }
    }

    /// A line reference as the axes it may be: an origin axis, an imported
    /// construction axis, by its geometry an origin axis on it, else that
    /// axis fixed.
    /// An origin axis of another component than the item's (mitcad#5112:
    /// the root's Y axis, which a plane at an angle in a component placed
    /// turned names), as its id (`y`) and the link (`OccurrenceLink`) from
    /// that component, placed once, to the item's, placed once or else at
    /// its first occurrence. None for the item's own origin, or where the
    /// decoder does not give the axis's component.
    pub(crate) fn foreign_origin(&self, r: &Reference) -> Option<(String, Value)> {
        let Reference::ConstructionAxis(c) = r else {
            return None;
        };
        let axis = c
            .origin
            .clone()
            .flatten()
            .filter(|o| matches!(o.as_str(), "X" | "Y" | "Z"))?
            .to_lowercase();
        let object = c
            .other
            .get("_f3d_origin_component")
            .and_then(Value::as_u64)?;
        let component = self.components.of_object(object)?;
        if component == self.component {
            return None;
        }
        let assembly = self.doc.assembly();
        let join = |path: &[mitcad_model::OccurrenceUid]| {
            path.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("/")
        };
        let source = match assembly.paths_to(component).as_slice() {
            [path] => join(path),
            _ => return None,
        };
        let target = assembly
            .paths_to(self.component)
            .iter()
            .min()
            .map(|p| join(p.as_slice()))?;
        Some((axis, json!({"source": source, "target": target})))
    }

    fn axis_options(&self, r: Option<&Reference>) -> Vec<Value> {
        let mut out = Vec::new();
        let Some(Reference::ConstructionAxis(c)) = r else {
            // An edge, a sketch line, or a cylindrical face's axis
            // (mitcad#178).
            return r.and_then(|r| self.pattern_axis(r)).into_iter().collect();
        };
        match c.origin.clone().flatten().as_deref() {
            Some(o @ ("X" | "Y" | "Z")) => return vec![json!(o.to_lowercase())],
            _ => {
                if let Some(uid) = c
                    .timeline_index
                    .flatten()
                    .and_then(|i| self.features.get(&i))
                {
                    return vec![json!(uid.to_string())];
                }
            }
        }
        let Some(g) = &c.geometry else {
            return out;
        };
        let (Some(o), Some(v)) = (g.origin, g.direction.and_then(geom::unit)) else {
            return out;
        };
        let o = mm3(o);
        let on = |p: [f64; 3]| {
            let d = geom::sub(p, o);
            geom::norm(geom::sub(d, geom::scale(v, geom::dot(d, v)))) < 1e-4
        };
        for (text, axis) in [("x", 0), ("y", 1), ("z", 2)] {
            let mut m = [0.0; 3];
            m[axis] = 1.0;
            if on([0.0; 3]) && geom::norm(geom::cross(v, m)) < 1e-9 {
                out.push(json!(text));
            }
        }
        out.push(json!({"origin": o, "direction": v}));
        out
    }

    /// A point reference as the points it may be: the origin, an imported
    /// construction point, else that point fixed.
    pub fn point_options(&self, r: Option<&Reference>) -> Vec<Value> {
        // A vertex (mitcad#186), named by the faces that meet at it.
        if let Some(Reference::Vertex(fp)) = r {
            let found = refs::resolve_vertex(self.doc, fp);
            if found.is_none() && crate::tracing() {
                eprintln!(
                    "import: a vertex input at {:?} mm is not in the replay",
                    fp.point.map(geom::mm3)
                );
                // Why the decoder found no position, and the names of the
                // faces the recipe gives.
                if let Some(f) = &fp.f3d {
                    eprintln!(
                        "import:   the vertex in the file's history: {:?}; its faces {:?}",
                        f.found, f.entities
                    );
                }
                for body in crate::body_scope::bodies(self.doc) {
                    eprintln!(
                        "import:   body {} box {:?}",
                        body.uid,
                        self.doc.kernel().bounding_box(body.shape).ok().flatten()
                    );
                    // The edges with an end near it.
                    let target = fp.point.map(geom::mm3);
                    for (name, curve) in self
                        .doc
                        .kernel()
                        .edge_geometries(body.shape)
                        .unwrap_or_default()
                    {
                        let (a, b) = match &curve {
                            mitcad_model::datum::CurveGeometry::Line { start, end }
                            | mitcad_model::datum::CurveGeometry::Circle { start, end, .. }
                            | mitcad_model::datum::CurveGeometry::Other { start, end, .. } => {
                                (*start, *end)
                            }
                        };
                        if let Some(t) = target
                            && geom::distance(t, a).min(geom::distance(t, b)) < 2.0
                        {
                            eprintln!("import:     edge {name:?} {} {a:?} -> {b:?}", curve.kind());
                        }
                    }
                }
            }
            return found
                .map(|(body, vertex)| json!({"body": body.to_string(), "vertex": vertex.to_string()}))
                .into_iter()
                .collect();
        }
        // A sketch point (mitcad#186).
        if let Some(Reference::SketchEntity(e)) = r {
            return (|| {
                if e.object_type.as_deref() != Some("SketchPoint") {
                    return None;
                }
                let s = self.sketches.get(&e.sketch_timeline_index.flatten()?)?;
                let point = s.ids.get(&e.id.clone().flatten()?)?;
                Some(json!({"sketch": s.uid.to_string(), "point": point}))
            })()
            .into_iter()
            .collect();
        }
        let Some(Reference::ConstructionPoint(c)) = r else {
            return Vec::new();
        };
        if c.origin.clone().flatten().is_some() {
            return vec![json!("origin")];
        }
        if let Some(uid) = c
            .timeline_index
            .flatten()
            .and_then(|i| self.features.get(&i))
        {
            return vec![json!(uid.to_string())];
        }
        c.geometry
            .as_ref()
            .and_then(|g| g.origin)
            .map(|p| vec![json!({"point": mm3(p)})])
            .unwrap_or_default()
    }

    /// The planes an offset plane may be measured from: its planar entity
    /// when the dump has it, else an origin plane or a planar face at
    /// `distance` behind it.
    /// The normal of an offset plane's base as MitCad has it: an origin
    /// plane's (`"xy"`, `"xz"`, `"yz"`), a construction plane's datum, or
    /// a planar face's outward normal; None for anything else.
    fn base_normal(&self, base: &Value) -> Option<[f64; 3]> {
        match base {
            Value::String(s) => match s.as_str() {
                "xy" => Some([0.0, 0.0, 1.0]),
                "xz" => Some([0.0, 1.0, 0.0]),
                "yz" => Some([1.0, 0.0, 0.0]),
                uid => match self.doc.datum(uid.parse().ok()?) {
                    Some(Datum::Plane(p)) => Some(p.normal()),
                    _ => None,
                },
            },
            Value::Object(o) => {
                let body = o.get("body")?.as_str()?;
                let face = o.get("face")?.as_str()?;
                refs::planar_faces(self.doc)
                    .into_iter()
                    .find(|(b, f, _)| b.to_string() == body && f.to_string() == face)
                    .map(|(_, _, p)| p.normal)
            }
            _ => None,
        }
    }

    fn offset_bases(
        &self,
        def: &Definition,
        origin: [f64; 3],
        normal: [f64; 3],
        distance: f64,
    ) -> Vec<Value> {
        let mut out = Vec::new();
        match &def.planar_entity {
            Some(Reference::ConstructionPlane(c)) => {
                match c.origin.clone().flatten().as_deref() {
                    Some(o @ ("XY" | "XZ" | "YZ")) => out.push(json!(o.to_lowercase())),
                    _ => {
                        if let Some(uid) = c
                            .timeline_index
                            .flatten()
                            .and_then(|i| self.features.get(&i))
                        {
                            out.push(json!(uid.to_string()));
                        } else if let Some(g) = &c.geometry
                            && let (Some(o), Some(n)) = (g.origin, g.normal.and_then(geom::unit))
                        {
                            // A plane off the timeline by its geometry (an
                            // `.ipt` part's work plane on a face): an
                            // origin plane or a planar face in it.
                            // With the offset along its normal giving the
                            // plane's place.
                            let o = mm3(o);
                            let close = |a: f64, b: f64| (a - b).abs() < 1e-6 * (1.0 + a.abs());
                            let on = |p: [f64; 3], m: [f64; 3]| {
                                geom::norm(geom::cross(n, m)) < 1e-9
                                    && geom::dot(geom::sub(p, o), n).abs() < 1e-4
                                    && close(geom::dot(geom::sub(origin, p), m), distance)
                            };
                            for (text, axis) in [("xy", 2), ("xz", 1), ("yz", 0)] {
                                let mut m = [0.0; 3];
                                m[axis] = 1.0;
                                if on([0.0; 3], m) {
                                    out.push(json!(text));
                                }
                            }
                            for (body, face, p) in refs::planar_faces(self.doc) {
                                if on(p.origin, p.normal) {
                                    out.push(json!({"body": body.to_string(),
                                                    "face": face.to_string()}));
                                }
                            }
                        }
                    }
                }
                return out;
            }
            Some(Reference::Face(fp)) => {
                if let Some((body, face)) = refs::resolve_face(self.doc, fp) {
                    out.push(json!({"body": body.to_string(), "face": face.to_string()}));
                }
                // Then the guesses below (mitcad#178): the face the
                // decoder names may have no geometry, or not be where the
                // replay has it; the plane the file stores tells.
            }
            _ => {}
        }
        // The base is `distance` back along its own normal.
        let close = |a: f64, b: f64| (a - b).abs() < 1e-6 * (1.0 + a.abs());
        for (text, axis) in [("xy", 2), ("xz", 1), ("yz", 0)] {
            let mut n = [0.0; 3];
            n[axis] = 1.0;
            if geom::norm(geom::cross(normal, n)) < 1e-9 && close(origin[axis], distance) {
                out.push(json!(text));
            }
        }
        for (body, face, p) in refs::planar_faces(self.doc) {
            if geom::norm(geom::cross(normal, p.normal)) < 1e-9
                && close(geom::dot(geom::sub(origin, p.origin), p.normal), distance)
            {
                out.push(json!({"body": body.to_string(), "face": face.to_string()}));
            }
        }
        // A face of another component's body where the design places it
        // (mitcad#3988): the file's plane is in the item's component's
        // coordinates, the face in its own component's, and the copies of
        // other documents are not among the bodies above while the design is
        // replayed (as for sketches on their faces, mitcad#3120). Each
        // placed body's planar faces are looked at where the design places
        // them (within the import's geometric tolerance and 1e-5 rad: the
        // file's placements carry its solve's rounding), and
        // `plane_link_options` tries the plane in each placement.
        let Some(target) = self
            .doc
            .assembly()
            .paths_to(self.component)
            .into_iter()
            .min()
        else {
            return out;
        };
        let into = inverse(&self.doc.path_transform(&target));
        let tolerance = refs::geometric_tolerance();
        let mut planes: HashMap<BodyUid, mitcad_import_base::planes::Planes> = HashMap::new();
        // Coplanar faces of many placed bodies (a frame's profiles side by
        // side) all give the plane: the first few are enough.
        let most = out.len() + PLACED_FACES;
        for instance in self.doc.instances() {
            if instance.component == self.component || out.len() >= most {
                continue;
            }
            let faces = planes
                .entry(instance.body)
                .or_insert_with(|| {
                    mitcad_import_base::planes::body_planar_faces(self.doc, instance.body)
                })
                .clone();
            let t = into.after(&instance.transform);
            for (face, p) in faces.iter() {
                let (o, n) = (t.apply_point(p.origin), t.apply_vector(p.normal));
                if geom::norm(geom::cross(normal, n)) >= 1e-5 {
                    continue;
                }
                let off = geom::dot(geom::sub(origin, o), n);
                if crate::tracing() && (off - distance).abs() <= 1.0 {
                    eprintln!(
                        "import: offset plane: {} {face} in {} at {o:?} normal {n:?}: {off:.6} mm \
                         from the file's plane, the offset {distance:.6} mm",
                        instance.body, instance.path_name
                    );
                }
                let base = json!({"body": instance.body.to_string(), "face": face.to_string()});
                if (off - distance).abs() <= tolerance && !out.contains(&base) {
                    out.push(base);
                }
            }
        }
        out
    }

    /// A construction point (mitcad#186): the point at the vertex or point,
    /// at the centre of the circle, or where the planes meet, as its
    /// definition says; else fixed where it is.
    fn point_datum(
        &mut self,
        item: &TimelineItem,
        detail: &mitcad_dump::ConstructionPointDetail,
    ) -> Result<Vec<Candidate>, String> {
        let mut candidates = Vec::new();
        if let Some(def) = &detail.definition {
            let entity = |key: &str| {
                def.other
                    .get(key)
                    .and_then(Value::as_object)
                    .map(|m| Reference::from_map(m.clone()))
            };
            let mut definitions: Vec<Value> = Vec::new();
            match def.definition_type.as_deref() {
                Some("ConstructionPointPointDefinition") => {
                    for point in self.point_options(entity("pointEntity").as_ref()) {
                        definitions.push(json!({"type": "point", "point": point}));
                    }
                }
                Some("ConstructionPointCenterDefinition") => {
                    // A circular edge or a spherical or toroidal face.
                    for e in self.entity_options(entity("circularEntity").as_ref()) {
                        definitions.push(json!({"type": "center", "entity": e}));
                    }
                }
                Some("ConstructionPointThreePlanesDefinition") => {
                    let one = self.plane_options(entity("planeOne").as_ref());
                    let two = self.plane_options(entity("planeTwo").as_ref());
                    let three = self.plane_options(entity("planeThree").as_ref());
                    for a in &one {
                        for b in &two {
                            for c in &three {
                                definitions.push(json!({"type": "three_planes", "plane1": a,
                                                        "plane2": b, "plane3": c}));
                            }
                        }
                    }
                }
                _ => {}
            }
            let direct = direct_entities(def);
            for (k, d) in definitions.into_iter().enumerate() {
                let mut c = Candidate::new(json!({"type": "construction_point", "definition": d}));
                c.input_provenance = if direct && k == 0 {
                    InputProvenance::Read
                } else {
                    InputProvenance::Inferred
                };
                candidates.push(c);
            }
        }
        if let Ok(fixed) = self.fixed_datum(item) {
            candidates.push(fixed);
        }
        if candidates.is_empty() {
            return Err("no geometry for the datum".to_owned());
        }
        Ok(candidates)
    }

    /// A construction axis (mitcad#186): through two points, along an edge
    /// or sketch line, through a round face, or where two planes meet, as
    /// its definition says, the direction as MitCad has it and then
    /// reversed (the one in the file's direction is kept); else fixed.
    fn axis_datum(
        &mut self,
        item: &TimelineItem,
        detail: &mitcad_dump::ConstructionAxisDetail,
    ) -> Result<Vec<Candidate>, String> {
        let mut candidates = Vec::new();
        if let Some(def) = &detail.definition {
            let entity = |key: &str| {
                def.other
                    .get(key)
                    .and_then(Value::as_object)
                    .map(|m| Reference::from_map(m.clone()))
            };
            let mut definitions: Vec<Value> = Vec::new();
            match def.definition_type.as_deref() {
                Some("ConstructionAxisEdgeDefinition") => {
                    for e in self.entity_options(entity("edgeEntity").as_ref()) {
                        definitions.push(json!({"type": "edge", "edge": e}));
                    }
                }
                Some("ConstructionAxisCircularFaceDefinition") => {
                    for f in self.entity_options(entity("circularFace").as_ref()) {
                        definitions.push(json!({"type": "circular_face", "face": f}));
                    }
                }
                // Normal to a face at a point (mitcad#186): through the point.
                Some("ConstructionAxisNormalToFaceAtPointDefinition") => {
                    // A face, or a plane: a profile is the plane of its
                    // sketch.
                    let face = entity("face");
                    let faces = match &face {
                        Some(Reference::Profile(_) | Reference::ConstructionPlane(_)) => {
                            self.plane_options(face.as_ref())
                        }
                        _ => self.entity_options(face.as_ref()),
                    };
                    let points = self.point_options(entity("pointEntity").as_ref());
                    for f in &faces {
                        for p in &points {
                            definitions.push(json!({"type": "normal_to_face_at_point",
                                                    "face": f, "point": p}));
                        }
                    }
                }
                // Perpendicular to a face where the axis' own origin is
                // (the file stores that point, no other input).
                Some("ConstructionAxisPerpendicularAtPointDefinition") => {
                    if let Some(at) = def
                        .other
                        .get("point")
                        .and_then(|v| serde_json::from_value::<[f64; 3]>(v.clone()).ok())
                    {
                        for f in self.entity_options(entity("face").as_ref()) {
                            definitions.push(json!({"type": "perpendicular_at_point",
                                "face": f, "point": {"point": mm3(at)}}));
                        }
                    }
                }
                Some("ConstructionAxisTwoPointDefinition") => {
                    let one = self.point_options(entity("pointEntityOne").as_ref());
                    let two = self.point_options(entity("pointEntityTwo").as_ref());
                    for a in &one {
                        for b in &two {
                            definitions.push(json!({"type": "two_points", "point1": a,
                                                    "point2": b}));
                        }
                    }
                }
                Some("ConstructionAxisTwoPlaneDefinition") => {
                    let one = self.plane_options(entity("planarEntityOne").as_ref());
                    let two = self.plane_options(entity("planarEntityTwo").as_ref());
                    for a in &one {
                        for b in &two {
                            definitions.push(json!({"type": "two_planes", "plane1": a,
                                                    "plane2": b}));
                        }
                    }
                }
                _ => {}
            }
            let direct = direct_entities(def);
            for (k, d) in definitions.into_iter().enumerate() {
                for flip in [false, true] {
                    let mut c = Candidate::new(json!({"type": "construction_axis",
                        "definition": d, "flip": flip}));
                    c.input_provenance = if direct && k == 0 && !flip {
                        InputProvenance::Read
                    } else {
                        InputProvenance::Inferred
                    };
                    candidates.push(c);
                }
            }
        }
        if let Ok(fixed) = self.fixed_datum(item) {
            candidates.push(fixed);
        }
        if candidates.is_empty() {
            return Err("no geometry for the datum".to_owned());
        }
        Ok(candidates)
    }

    fn fixed_datum(&self, item: &TimelineItem) -> Result<Candidate, String> {
        // The dump's geometry: a point's three numbers, an axis' line.
        let g = match &item.detail {
            Some(Detail::ConstructionPoint(p)) => json!(p.geometry.ok_or("no point geometry")?),
            Some(Detail::ConstructionAxis(a)) => {
                let g = a.geometry.as_ref().ok_or("no axis geometry")?;
                json!({"origin": g.origin, "direction": g.direction})
            }
            Some(Detail::Other(map)) => map
                .get("geometry")
                .cloned()
                .ok_or("no geometry for the datum")?,
            _ => return Err("no geometry for the datum".to_owned()),
        };
        let g = &g;
        let v =
            |key: &str| -> Option<[f64; 3]> { serde_json::from_value(g.get(key)?.clone()).ok() };
        match item.object_type() {
            Some("ConstructionAxis") => {
                let origin = v("origin").ok_or("no axis origin")?;
                let direction = v("direction")
                    .and_then(geom::unit)
                    .ok_or("no axis direction")?;
                Ok(
                    Candidate::new(json!({"type": "construction_axis", "definition":
                    {"type": "fixed", "origin": mm3(origin), "direction": direction}}))
                    .with_note("a fixed axis"),
                )
            }
            Some("ConstructionPoint") => {
                let p: [f64; 3] = serde_json::from_value(g.clone()).map_err(|e| e.to_string())?;
                Ok(
                    Candidate::new(json!({"type": "construction_point", "definition":
                    {"type": "fixed", "point": mm3(p)}}))
                    .with_note("a fixed point"),
                )
            }
            _ => Err("not a datum".to_owned()),
        }
    }

    // Features.

    pub(crate) fn translate(
        &mut self,
        index: i64,
        item: &TimelineItem,
    ) -> Result<Vec<Candidate>, String> {
        let outer = self.translating.replace(index);
        let translated = crate::timed_step("translation", || self.translate_item(index, item));
        self.translating = outer;
        // The learning dump keeps them (mitcad#96), outside the item's time.
        self.learn_offered_paused(index, item, &translated);
        translated
    }

    fn translate_item(
        &mut self,
        index: i64,
        item: &TimelineItem,
    ) -> Result<Vec<Candidate>, String> {
        let Some(object_type) = item.object_type() else {
            // A step on a mesh body (mitcad#2899, `meshes.rs`).
            if let Some(translated) = self.mesh_step(item) {
                return translated;
            }
            return Err("unknown timeline item (type not decoded)".to_owned());
        };
        // Sheet-metal items the decoder read (mitcad#211).
        if let Some(Detail::Other(map)) = &item.detail
            && let Some(sheet) = map.get("sheet").and_then(Value::as_object)
        {
            let families = self.families;
            return families.sheet_item(self, index, item, sheet);
        }
        if let Some(Detail::Other(map)) = &item.detail
            && let Some(e) = map.get("_sheet_error").and_then(Value::as_str)
        {
            return Err(format!("a sheet-metal item not decoded: {e}"));
        }
        if let Some(reason) = not_translated(object_type) {
            return Err(reason.to_owned());
        }
        match (&item.detail, object_type) {
            (Some(Detail::Extrude(d)), _) => {
                // The file's own letters of the texts it extrudes where the
                // installed font draws them otherwise (mitcad#3875).
                let letters = self.file_letters(index, d);
                // Texts in fonts that are not installed: the cause the
                // note names when no definition gives the file's result
                // (mitcad#4196).
                self.missing_fonts = self.fonts_not_installed(d);
                let mut candidates = self.extrude(index, item, d)?;
                if let Some(note) = letters {
                    for c in &mut candidates {
                        c.note = Some(match c.note.take() {
                            Some(n) => format!("{n}; {note}"),
                            None => note.clone(),
                        });
                    }
                }
                Ok(candidates)
            }
            (Some(Detail::Revolve(d)), _) => self.revolve(index, d),
            (Some(Detail::Fillet(d)), _) => {
                let c = self.fillet(d)?;
                Ok(self.families.dressups_on_sheets(self, c, true))
            }
            (Some(Detail::Chamfer(d)), _) => {
                let c = self.chamfer(d)?;
                Ok(self.families.dressups_on_sheets(self, c, false))
            }
            // Sweeps, pipes and lofts (F3).
            (Some(Detail::Sweep(d)), _) => self.sweep(index, d),
            (Some(Detail::Pipe(d)), _) => self.pipe(index, d),
            (Some(_), "LoftFeature") => self.loft(item),
            // Coils of sketch profiles (the `.ipt` import's).
            (Some(Detail::Coil(d)), _) if d.other.contains_key("profile") => {
                self.coil_helix(index, d)
            }
            // Primitives and coils placed on a plane (mitcad#25).
            (Some(Detail::Primitive(d)), t) => {
                let families = self.families;
                families.primitive(self, index, t, d)
            }
            (Some(Detail::Coil(d)), _) => {
                let families = self.families;
                families.coil_primitive(self, index, d)
            }
            // Emboss (mitcad#458).
            (Some(Detail::Emboss(d)), _) => self.emboss(index, d),
            // Drafts (mitcad#1363).
            (Some(Detail::Draft(d)), _) => self.draft(d),
            // Ribs and boundary patches the `.ipt` decoder read (mitcad#2790).
            (Some(Detail::Other(m)), "RibFeature") if m.contains_key("thickness") => self.rib(m),
            (Some(Detail::Other(m)), "BoundaryPatchFeature") if m.contains_key("profile") => {
                self.boundary_patch(index, m)
            }
            // Generated spur gears' teeth the `.ipt` decoder read (mitcad#6220).
            (Some(Detail::Other(m)), "SpurGearFeature") => self.spur_gear(m),
            // Patterns at points the `.sldprt` decoder read (mitcad#2930).
            (Some(Detail::Other(m)), "PointPatternFeature") => self.point_pattern(m),
            // Knits of surfaces the `.sldprt` decoder read (mitcad#2930).
            (Some(Detail::Other(m)), "StitchFeature") => self.stitch(m),
            (Some(Detail::Other(m)), "SurfaceOffsetFeature") => self.surface_offset(m),
            (Some(Detail::Other(m)), "ThickenFeature") => self.thicken(m),
            // Surface cuts, trimmed and extended surfaces it read
            // (mitcad#6547).
            (Some(Detail::Other(m)), "SurfaceCutFeature") => self.surface_cut(m),
            (Some(Detail::Other(m)), "SurfaceTrimFeature") => self.surface_trim(m),
            (Some(Detail::Other(m)), "SurfaceExtendFeature") => self.surface_extension(m),
            (_, "BaseFeature") => Err("a base feature: the file's bodies as they are".to_owned()),
            // Bodies of other documents (mitcad#324).
            (_, "DerivedContext") => self.derive(index, item),
            (
                _,
                t @ ("CombineFeature"
                | "MirrorFeature"
                | "CircularPatternFeature"
                | "RectangularPatternFeature"
                | "PathPatternFeature"
                | "ShellFeature"
                | "OffsetFacesFeature"
                | "MoveFeature"
                | "SplitBodyFeature"
                | "SplitFaceFeature"
                | "HoleFeature"
                | "ThreadFeature"
                | "ReplaceFaceFeature"
                | "RemoveFeature"
                | "DeleteFaceFeature"
                | "CopyPasteBodies"
                | "MoveFaceFeature"
                | "AlignFeature"
                | "ScaleFeature"),
            ) => self.translate_op(t, item),
            // (A feature the reader does not translate says why itself,
            // mitcad#7372.)
            (None, t) => Err(item
                .props
                .as_ref()
                .and_then(|p| p.get("notTranslated"))
                .and_then(Value::as_str)
                .map_or_else(|| format!("{t}: no details decoded"), str::to_owned)),
            (_, t) => Err(format!("{t} is not supported yet")),
        }
    }

    /// The curves a thin extrusion follows (mitcad#463) and whether they
    /// are exact: the sketch curves of its profile when it names them (an
    /// open path in a dump), else, when its sketch has no regions, the
    /// sketch's curves that are not construction geometry; None otherwise.
    pub(crate) fn wall_curves(
        &self,
        profiles: &[Reference],
        sketch: i64,
    ) -> Option<(Vec<String>, bool)> {
        let info = self.sketches.get(&sketch)?;
        let named: Option<Vec<String>> = profiles
            .iter()
            .map(|p| match path_curve(p) {
                Some((s, id)) if s == sketch => info.ids.get(&id).cloned(),
                _ => None,
            })
            .collect();
        if let Some(named) = named.filter(|n| !n.is_empty()) {
            return Some((named, true));
        }
        self.sketch_wall_curves(sketch).map(|c| (c, false))
    }

    /// A sketch's curves that are not construction geometry, when it has
    /// no regions.
    fn sketch_wall_curves(&self, sketch: i64) -> Option<Vec<String>> {
        let uid = self.sketches.get(&sketch)?.uid;
        if !self.doc.sketch_output(uid)?.region_info.is_empty() {
            return None;
        }
        let mitcad_model::FeatureDef::Sketch(def) = &self.doc.feature(uid)?.def else {
            return None;
        };
        let curves: Vec<String> = def
            .entities
            .iter()
            .filter(|e| !e.construction && !e.is_point())
            .map(|e| e.id.curve_name())
            .collect();
        (!curves.is_empty()).then_some(curves)
    }

    /// The sketch of profile references, or of the last sketch before the
    /// item when the dump does not name it.
    pub fn profile_sketch(
        &self,
        profiles: &[Reference],
        index: i64,
    ) -> Result<(i64, bool), String> {
        let named = profiles.iter().find_map(|p| match p {
            Reference::Profile(p) => p.sketch_timeline_index.flatten(),
            // Sketch curves of an open path (a thin extrusion's, mitcad#463).
            _ => path_curve(p).map(|(sketch, _)| sketch),
        });
        if let Some(i) = named {
            return if self.sketches.contains_key(&i) {
                Ok((i, false))
            } else {
                Err(format!("its sketch (item {i}) was not imported"))
            };
        }
        self.sketches
            .keys()
            .filter(|k| **k < index)
            .max()
            .map(|k| (*k, true))
            .ok_or_else(|| "no sketch before it".to_owned())
    }

    /// Region sets to try: matched by area and centroid when the dump has
    /// them (a region, each of several alike as a guess, or else a union of
    /// regions first), else every set of as many regions as the item used,
    /// largest first, with their total area (mm²).
    pub fn region_sets(
        &mut self,
        profiles: &[Reference],
        sketch: i64,
        depth: Option<f64>,
        target_area: Option<f64>,
    ) -> Result<Vec<RegionSet>, String> {
        self.region_sets_probing(profiles, sketch, depth, target_area, true)
    }

    /// [`Importer::region_sets`], with the regions the history's next states
    /// change probed only when `probe` (the probes cost seconds on large
    /// bodies, mitcad#181: not where the decoded profiles give the regions).
    pub(crate) fn region_sets_probing(
        &mut self,
        profiles: &[Reference],
        sketch: i64,
        depth: Option<f64>,
        target_area: Option<f64>,
        probe: bool,
    ) -> Result<Vec<RegionSet>, String> {
        let info = self.sketches[&sketch].clone();
        let output = self
            .doc
            .sketch_output(info.uid)
            .ok_or("its sketch did not evaluate")?;
        let regions: Vec<Region> = output.region_info.clone();
        let frame = output.frame;
        let regions = &regions[..];
        if regions.is_empty() {
            return Err("its sketch has no profiles".to_owned());
        }
        let key = |r: &Region| r.profile.key.to_string();
        // By area and centroid (external dumps' profiles).
        let measured: Vec<_> = profiles
            .iter()
            .filter_map(|p| match p {
                Reference::Profile(p) => Some((p.area?, p.centroid?)),
                _ => None,
            })
            .collect();
        let mut first: Vec<RegionSet> = Vec::new();
        // By the boundaries the file selected (mitcad#6194).
        let outlined = regions_in_outlines(profiles, regions);
        if let Some((chosen, whole)) = &outlined {
            if crate::tracing() {
                eprintln!(
                    "import:   {} selected boundaries hold {} of {} regions, {:.3} mm2",
                    profiles.len(),
                    chosen.len(),
                    regions.len(),
                    chosen.iter().map(|&i| regions[i].area).sum::<f64>()
                );
            }
            let set = RegionSet {
                keys: chosen.iter().map(|&i| key(&regions[i])).collect(),
                area: chosen.iter().map(|&i| regions[i].area).sum(),
                parts: chosen
                    .iter()
                    .map(|&i| (regions[i].centroid, regions[i].area))
                    .collect(),
                measured: !whole,
                ..RegionSet::default()
            };
            if *whole {
                return Ok(vec![set]);
            }
            first = vec![set];
        }
        if outlined.is_none() && !measured.is_empty() && measured.len() == profiles.len() {
            // Each profile's regions of its area and centroid: several
            // when the sketch has regions alike (rings of one area about
            // one centre), and then each choice of regions apart from
            // the other profiles' is a guess. Without one,
            // a union of regions of that area and centroid (a line that
            // bounds another feature's profile splits this one in
            // MitCad's sketch), tried before the sets found without the
            // measures.
            let mut order: Vec<&Region> = regions.iter().collect();
            order.sort_by(|a, b| b.area.total_cmp(&a.area));
            let areas: Vec<f64> = order.iter().map(|r| r.area).collect();
            let mut unions = false;
            let found: Vec<Vec<Vec<&Region>>> = measured
                .iter()
                .map(|&(area, centroid)| {
                    let area = area * 100.0;
                    let c = [mm(centroid[0]), mm(centroid[1])];
                    let tol = 1e-3 * area.sqrt().max(1.0);
                    let fits = |set: &[&Region]| {
                        let a: f64 = set.iter().map(|r| r.area).sum();
                        let m = set.iter().fold([0.0, 0.0], |m, r| {
                            [m[0] + r.centroid[0] * r.area, m[1] + r.centroid[1] * r.area]
                        });
                        a > 0.0
                            && (a - area).abs() <= 1e-3 * area.abs().max(1e-6)
                            && (m[0] / a - c[0]).hypot(m[1] / a - c[1]) <= tol
                    };
                    let single: Vec<Vec<&Region>> = regions
                        .iter()
                        .filter(|r| fits(&[*r]))
                        .map(|r| vec![r])
                        .collect();
                    if !single.is_empty() {
                        return single;
                    }
                    unions = true;
                    // (The search may give a set more than once.)
                    let mut sets = area_subsets(&areas, area, 12);
                    sets.sort();
                    sets.dedup();
                    sets.into_iter()
                        .map(|s| s.into_iter().map(|i| order[i]).collect::<Vec<_>>())
                        .filter(|s| s.len() > 1 && fits(s))
                        .collect()
                })
                .collect();
            if crate::tracing() {
                eprintln!(
                    "import:   measured profiles {measured:?}: {:?} choices{}",
                    found.iter().map(Vec::len).collect::<Vec<_>>(),
                    if unions { " (unions)" } else { "" }
                );
                for options in found
                    .iter()
                    .filter(|f| f.len() > 1 || f.iter().any(|g| g.len() > 1))
                {
                    for g in options.iter().take(4) {
                        let parts: Vec<String> = g
                            .iter()
                            .map(|r| format!("{:.3}@{:.3?}", r.area, r.centroid))
                            .collect();
                        eprintln!("import:     {}", parts.join(" + "));
                    }
                }
            }
            if found.iter().all(|f| !f.is_empty()) {
                let mut chosen: Vec<Vec<&Region>> = vec![Vec::new()];
                for options in &found {
                    let mut next = Vec::new();
                    for c in &chosen {
                        for group in options {
                            let apart =
                                !group.iter().any(|r| c.iter().any(|d| std::ptr::eq(*d, *r)));
                            if next.len() < 32 && apart {
                                let mut c = c.clone();
                                c.extend(group.iter().copied());
                                next.push(c);
                            }
                        }
                    }
                    chosen = next;
                }
                // One way to take the regions apart is no guess.
                let alike = chosen.len() > 1;
                let sets: Vec<RegionSet> = chosen
                    .into_iter()
                    .map(|c| RegionSet {
                        keys: c.iter().map(|r| key(r)).collect(),
                        guess: alike,
                        area: c.iter().map(|r| r.area).sum(),
                        parts: c.iter().map(|r| (r.centroid, r.area)).collect(),
                        probe: None,
                        measured: unions && !alike,
                        exact: false,
                        inferred: false,
                        slivers: Vec::new(),
                        side: None,
                    })
                    .collect();
                // Unions come before the sets found without the measures.
                if unions {
                    first = sets;
                } else if !sets.is_empty() {
                    return Ok(sets);
                }
            }
        }
        let n = profiles.len().max(1);
        // Construction curves are not decoded, so the file's profiles may be
        // unions of MitCad's regions: the regions whose material the next
        // history states change, probed in both directions, come first.
        let mut probed = if probe {
            self.probed_sets(info.uid, frame, regions, depth, target_area)
        } else {
            Vec::new()
        };
        let mut order: Vec<&Region> = regions.iter().collect();
        order.sort_by(|a, b| b.area.total_cmp(&a.area));
        // The sets of any number of regions whose area is the one the
        // history's change asks for (the file's profiles may be unions of
        // MitCad's regions where construction lines split them, so the
        // decoded count is no limit).
        if let Some(target) = target_area {
            let areas: Vec<f64> = order.iter().map(|r| r.area).collect();
            for chosen in area_subsets(&areas, target, 6) {
                let set = RegionSet {
                    keys: chosen.iter().map(|&i| key(order[i])).collect(),
                    guess: true,
                    area: chosen.iter().map(|&i| order[i].area).sum(),
                    parts: chosen
                        .iter()
                        .map(|&i| (order[i].centroid, order[i].area))
                        .collect(),
                    probe: None,
                    measured: false,
                    exact: false,
                    inferred: false,
                    slivers: Vec::new(),
                    side: None,
                };
                if !probed.iter().any(|p| same_keys(&p.keys, &set.keys)) {
                    probed.push(set);
                }
            }
            let narrow: std::collections::HashSet<String> = regions
                .iter()
                .filter(|r| narrower_than(r, refs::geometric_tolerance()))
                .map(&key)
                .collect();
            probed = area_sets_before_short_probes(probed, target, &narrow);
        }
        let mut all = RegionSet {
            keys: order.iter().map(|r| key(r)).collect(),
            guess: false,
            area: order.iter().map(|r| r.area).sum(),
            parts: order.iter().map(|r| (r.centroid, r.area)).collect(),
            probe: None,
            measured: false,
            exact: false,
            inferred: false,
            slivers: Vec::new(),
            side: None,
        };
        // (A probe that finds every region keeps what it found.)
        all.probe = probed
            .iter()
            .find(|p| same_keys(&p.keys, &all.keys))
            .and_then(|p| p.probe);
        // (A union a probe also found keeps what the probe found.)
        let with_first = |mut sets: Vec<RegionSet>| {
            let mut first = first.clone();
            for f in &mut first {
                if let Some(s) = sets.iter().find(|s| same_keys(&s.keys, &f.keys)) {
                    f.probe = f.probe.or(s.probe);
                }
            }
            sets.retain(|s| !first.iter().any(|f| same_keys(&f.keys, &s.keys)));
            first.into_iter().chain(sets).collect::<Vec<_>>()
        };
        if n >= regions.len() {
            probed.retain(|p| !same_keys(&p.keys, &all.keys));
            probed.insert(0, all);
            return Ok(with_first(probed));
        }
        let mut sets: Vec<RegionSet> = Vec::new();
        combinations(order.len(), n, 2000, &mut |c| {
            sets.push(RegionSet {
                keys: c.iter().map(|&i| key(order[i])).collect(),
                guess: !sets.is_empty(),
                area: c.iter().map(|&i| order[i].area).sum(),
                parts: c
                    .iter()
                    .map(|&i| (order[i].centroid, order[i].area))
                    .collect(),
                probe: None,
                measured: false,
                exact: false,
                inferred: false,
                slivers: Vec::new(),
                side: None,
            });
        });
        sets.push(RegionSet { guess: true, ..all });
        sets.retain(|s| !probed.iter().any(|p| same_keys(&p.keys, &s.keys)));
        probed.extend(sets);
        Ok(with_first(probed))
    }

    /// The regions the decoded profile loops select (`_f3d_profile_loops`
    /// of the item's detail, mitcad#96), mapped by
    /// [`crate::profiles::mapped_regions`] with the file's geometry of the
    /// sketch's curves.
    pub fn mapped_set(
        &self,
        other: &serde_json::Map<String, Value>,
        sketch: i64,
    ) -> Option<RegionSet> {
        let Some(loops) = other.get("_f3d_profile_loops") else {
            return self.text_set(other.get("_f3d_text_profiles")?, sketch);
        };
        self.mapped_set_of(loops, sketch)
    }

    /// The file's curves of the sketch at timeline item `sketch`, as
    /// [`crate::profiles::mapped_with`] reads them.
    fn file_curves(&self, sketch: i64) -> Option<FileCurves> {
        let detail = self
            .dump
            .timeline_items()
            .iter()
            .enumerate()
            .find(|(p, it)| it.index.unwrap_or(*p as i64) == sketch)
            .and_then(|(_, it)| match &it.detail {
                Some(Detail::Sketch(s)) => Some(s),
                _ => None,
            })?;
        let ids = |keep: &dyn Fn(&mitcad_dump::SketchCurve) -> bool| {
            detail
                .curves
                .iter()
                .flatten()
                .filter(|c| keep(c))
                .filter_map(|c| c.id.clone())
                .collect()
        };
        Some(FileCurves {
            curves: detail
                .curves
                .iter()
                .flatten()
                .filter_map(|c| Some((c.id.clone()?, c.geometry.clone()?)))
                .collect(),
            construction: ids(&|c| {
                c.is_construction == Some(true) || c.is_center_line == Some(true)
            }),
            linked: ids(&|c| c.is_linked == Some(true) || c.is_reference == Some(true)),
        })
    }

    /// Whether the profile of an extrusion or revolution (item `index`) no
    /// longer closes in its sketch, though the sketch has every curve it
    /// names ([`crate::profiles::opened`], mitcad#5112).
    pub(crate) fn profile_opened(&self, index: i64, detail: &Detail) -> bool {
        let (profile, other) = match detail {
            Detail::Extrude(d) => (&d.profile, &d.other),
            Detail::Revolve(d) => (&d.profile, &d.other),
            _ => return false,
        };
        let Some(loops) = other.get("_f3d_profile_loops") else {
            return false;
        };
        let Ok((sketch, _)) = self.profile_sketch(&profiles_of(profile, other), index) else {
            return false;
        };
        self.file_curves(sketch)
            .is_some_and(|c| crate::profiles::opened(loops, &c.curves, &c.construction, &c.linked))
    }

    /// [`Importer::mapped_set`] of the decoded loops `loops`.
    fn mapped_set_of(&self, loops: &Value, sketch: i64) -> Option<RegionSet> {
        let info = self.sketches.get(&sketch)?;
        let output = self.doc.sketch_output(info.uid)?;
        let regions = &output.region_info;
        let FileCurves {
            curves,
            construction,
            linked,
        } = self.file_curves(sketch)?;
        let back: HashMap<&str, &str> = info
            .ids
            .iter()
            .map(|(file, ours)| (ours.as_str(), file.as_str()))
            .collect();
        if crate::tracing() {
            let mut named: Vec<String> = info
                .ids
                .iter()
                .filter(|(file, _)| curves.contains_key(file.as_str()))
                .map(|(file, ours)| format!("{file}={ours}"))
                .collect();
            named.sort();
            eprintln!(
                "import: [{:.2}] profile sketch curves (file=ours): {}",
                crate::trace_clock(),
                named.join(" ")
            );
        }
        let views: Vec<crate::profiles::RegionView> = regions
            .iter()
            .zip(interior_points(regions))
            .map(|(r, inside)| crate::profiles::RegionView {
                inside,
                outer: r.profile.loops.first().and_then(|l| {
                    l.segments
                        .iter()
                        .map(|s| {
                            back.get(s.key.curve.to_string().as_str())
                                .map(|f| f.to_string())
                        })
                        .collect()
                }),
                rings: std::iter::once(r.outline.clone())
                    .chain(r.holes.iter().cloned())
                    .collect(),
            })
            .collect();
        if crate::tracing() {
            // The sketch as the model solved it: its curves and regions.
            for (uid, c) in &output.solved.curves {
                let text = format!("{c:?}");
                let ours = uid.curve_name();
                let file = back.get(ours.as_str()).copied().unwrap_or("-");
                // (A spline whole, with its control points and knots: what
                // the kernel fails on is repeated from them, mitcad#6282.)
                eprintln!(
                    "import:   curve {ours} ({file}): {}",
                    text.chars().take(4000).collect::<String>()
                );
            }
            for r in regions {
                eprintln!("import:   region {} of {:.1} mm2", r.profile.key, r.area);
            }
        }
        let (chosen, exact, inferred) =
            crate::profiles::mapped_with(loops, &curves, &construction, &linked, &views)?;
        // Slivers narrower than the import's tolerance (twice their area
        // over their boundary's length) among wider regions (mitcad#4069: a
        // line the sketch draws twice, which a solve within the tolerance
        // leaves 1.4e-5 mm off the other, makes slivers along it that the
        // loops' curves bound too): between two chosen regions they join
        // them, beside one they add a wall 1.4e-5 mm thin. Both are tried
        // ([`RegionSet::variants`], [`slivers_among`]).
        let chosen_regions: Vec<&Region> = chosen.iter().map(|&i| &regions[i]).collect();
        let slivers = slivers_among(&chosen_regions, refs::geometric_tolerance());
        if crate::tracing() {
            eprintln!(
                "import: [{:.2}] profile loops select {} of {} regions, exact={exact} \
                 inferred={inferred}, areas {:?}",
                crate::trace_clock(),
                chosen.len(),
                regions.len(),
                chosen.iter().map(|&i| regions[i].area).collect::<Vec<_>>()
            );
        }
        Some(RegionSet {
            keys: chosen
                .iter()
                .map(|&i| regions[i].profile.key.to_string())
                .collect(),
            guess: false,
            area: chosen.iter().map(|&i| regions[i].area).sum(),
            parts: chosen
                .iter()
                .map(|&i| (regions[i].centroid, regions[i].area))
                .collect(),
            probe: None,
            measured: false,
            exact,
            inferred,
            slivers,
            side: None,
        })
    }

    /// The profile of an extrusion whose profiles the file takes from
    /// several sketches (`_f3d_profile_sources`, mitcad#3770: a cut of the
    /// regions of two sketches on one face) as a profile of curves
    /// (`profile_curves`, mitcad#3212): per sketch the curves that bound the
    /// regions its decoded loops select, `first` (the sketch the other
    /// candidates use, whose plane and normal the extrusion's direction is
    /// measured on) first; with the regions' total area (mm²). None when a
    /// sketch is not imported, its loops select nothing, or a curve bounds
    /// the selected regions only along a part of it ([`boundary_curves`]).
    pub(crate) fn profile_curve_entries(
        &self,
        other: &serde_json::Map<String, Value>,
        first: i64,
    ) -> Option<(Vec<Value>, f64)> {
        let sources = other.get("_f3d_profile_sources")?.as_array()?;
        let mut entries: Vec<(i64, Value)> = Vec::new();
        let mut area = 0.0;
        // (Traced where a sketch's part refuses it: the item's sketch,
        // what its loops select.)
        let refused = |sketch: i64, keys: Option<&[String]>| {
            if crate::tracing() {
                eprintln!(
                    "import: profiles of several sketches not as curves: item {sketch}, \
                     regions {keys:?}"
                );
            }
        };
        for source in sources {
            let sketch = source["sketch_timeline_index"].as_i64()?;
            let Some(info) = self.sketches.get(&sketch) else {
                refused(sketch, None);
                return None;
            };
            let Some(set) = self.mapped_set_of(&source["loops"], sketch) else {
                refused(sketch, None);
                return None;
            };
            let output = self.doc.sketch_output(info.uid)?;
            let Some(curves) = boundary_curves(&output.region_info, &set.keys) else {
                refused(sketch, Some(set.keys.as_slice()));
                return None;
            };
            area += set.area;
            entries.push((
                sketch,
                json!({"sketch": info.uid.to_string(), "curves": curves}),
            ));
        }
        if entries.len() < 2 || !entries.iter().any(|(s, _)| *s == first) {
            return None;
        }
        entries.sort_by_key(|(s, _)| *s != first);
        if crate::tracing() {
            eprintln!(
                "import: profiles of {} sketches as curves: {:?}",
                entries.len(),
                entries
                    .iter()
                    .map(|(_, e)| e.to_string())
                    .collect::<Vec<_>>()
            );
        }
        Some((entries.into_iter().map(|(_, e)| e).collect(), area))
    }

    /// The letters of the texts an extrusion's text profiles name
    /// (`_f3d_text_profiles`: `texts`, the file's text ids; `profiles`, how
    /// many profiles the item selects; `only`, all of them the texts';
    /// `whole`, each text selected whole, as an emboss's is, mitcad#5404),
    /// mitcad#1177: the file's text profiles have no loops of sketch
    /// curves, one profile a letter (the drill index's 59 profiles are the
    /// 59 letters of its text). The regions bounded by one glyph contour
    /// that is a letter's outline (not a counter), and the pieces of the
    /// letters that the sketch's curves cross (mitcad#5104: letters that
    /// dip below their baseline into the profile circle they run along);
    /// exact when the item selects only the texts' profiles, as many as
    /// there are letters (or the texts whole), and each region is (a piece
    /// of) one letter, every letter among them.
    fn text_set(&self, named: &Value, sketch: i64) -> Option<RegionSet> {
        let info = self.sketches.get(&sketch)?;
        let output = self.doc.sketch_output(info.uid)?;
        let texts: Vec<u32> = named["texts"]
            .as_array()?
            .iter()
            .filter_map(|t| info.ids.get(t.as_str()?))
            .filter_map(|ours| ours.strip_prefix('t')?.parse().ok())
            .collect();
        if texts.is_empty() {
            return None;
        }
        let letters: std::collections::BTreeSet<mitcad_model::topo::CurveId> = output
            .texts
            .iter()
            .filter(|t| texts.contains(&t.id.0))
            .flat_map(mitcad_model::sketch::text::letter_contours)
            .collect();
        // The texts' contours, letters' outlines and counters, sampled.
        let contours: Vec<(&mitcad_model::topo::CurveId, Vec<[f64; 2]>)> = output
            .texts
            .iter()
            .filter(|t| texts.contains(&t.id.0))
            .flat_map(|t| t.contours.iter())
            .map(|c| {
                let points = c
                    .parts
                    .iter()
                    .flat_map(|part| {
                        let (lo, hi) = part.domain();
                        part.sample(lo, hi)
                    })
                    .collect();
                (&c.id, points)
            })
            .collect();
        // Inside the letters: wound round by their contours (a counter
        // winds the other way; where neighbouring letters overlap, twice).
        let in_letters = |p: [f64; 2]| {
            contours
                .iter()
                .map(|(_, polygon)| winding_number(polygon, p))
                .sum::<i32>()
                != 0
        };
        let regions = &output.region_info;
        let inside = interior_points(regions);
        // A letter's region, or the regions of letters that overlap their
        // neighbours a little (as fonts draw joined letters; mitcad#2930: a
        // wheel's text, one letter left out): bounded by letters' outlines
        // only (a counter's is not a letter's). And a piece of a letter that
        // a sketch curve crosses (mitcad#5104: letters dipping below their
        // baseline into the profile circle they run along, cut in two by
        // it): bounded by a contour of the texts and inside the letters
        // (the file's text profiles are the letters whatever the sketch's
        // curves; a region round the letters has them as holes).
        let chosen: Vec<usize> = regions
            .iter()
            .enumerate()
            .filter(|(i, r)| {
                let outer: Vec<&mitcad_model::topo::CurveId> =
                    r.profile.key.segments().map(|s| &s.curve).collect();
                if outer.is_empty() {
                    return false;
                }
                outer.iter().all(|c| letters.contains(*c))
                    || (outer.iter().any(|c| contours.iter().any(|(id, _)| id == c))
                        && in_letters(inside[*i].unwrap_or(r.centroid)))
            })
            .map(|(i, _)| i)
            .collect();
        if chosen.is_empty() {
            return None;
        }
        // The letters whose outlines bound each chosen region.
        let letters_of = |i: usize| -> BTreeSet<&mitcad_model::topo::CurveId> {
            regions[i]
                .profile
                .key
                .segments()
                .map(|s| &s.curve)
                .filter(|c| letters.contains(*c))
                .collect()
        };
        let covered: BTreeSet<&mitcad_model::topo::CurveId> =
            chosen.iter().flat_map(|&i| letters_of(i)).collect();
        // An emboss's text profile is the whole text (`whole`, mitcad#5404):
        // one profile a text, every letter of it, not one a letter.
        let counted =
            named["whole"] == true || named["profiles"].as_u64() == Some(letters.len() as u64);
        let exact = named["only"] == true
            && counted
            && covered.len() == letters.len()
            && chosen.iter().all(|&i| letters_of(i).len() == 1);
        if crate::tracing() {
            eprintln!(
                "import: text profiles select {} regions of {} letters ({} letters' outlines \
                 among them) of {} regions, exact={exact}",
                chosen.len(),
                letters.len(),
                covered.len(),
                regions.len(),
            );
            // Each chosen region's loops (mitcad#5104, mitcad#5030: the
            // pieces of letters a curve crosses, "it does not connect to
            // the previous segment of its loop"): the widest step between
            // its pieces in the loop's order, with the kinds of the pieces
            // on either side of it, and its shortest piece; a loop that
            // closes is traced too, so that a quiet trace is not taken for
            // a line cut off.
            for &i in &chosen {
                for (n, lp) in regions[i].profile.loops.iter().enumerate() {
                    let reversed = lp.reversed();
                    let ends: Vec<Option<([f64; 2], [f64; 2])>> = lp
                        .segments
                        .iter()
                        .zip(&reversed)
                        .map(|(s, &back)| {
                            segment_ends(&s.geometry)
                                .map(|(a, b)| if back { (b, a) } else { (a, b) })
                        })
                        .collect();
                    let mut widest = (0.0_f64, String::new(), "", "");
                    for k in 0..ends.len() {
                        let next = (k + 1) % ends.len();
                        if let (Some((_, end)), Some((start, _))) = (ends[k], ends[next]) {
                            let step = (end[0] - start[0]).hypot(end[1] - start[1]);
                            if step > widest.0 {
                                widest = (
                                    step,
                                    lp.segments[next].key.to_string(),
                                    segment_kind(&lp.segments[k].geometry),
                                    segment_kind(&lp.segments[next].geometry),
                                );
                            }
                        }
                    }
                    let shortest = ends
                        .iter()
                        .zip(&lp.segments)
                        .filter_map(|(e, s)| {
                            e.map(|(a, b)| ((a[0] - b[0]).hypot(a[1] - b[1]), s.key.to_string()))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0));
                    eprintln!(
                        "import:   text region {} loop {n}: {} pieces, the widest step \
                         {:.3e} mm before {} (a {} after a {}), the shortest piece {:?}{}",
                        regions[i].profile.key,
                        ends.len(),
                        widest.0,
                        widest.1,
                        widest.3,
                        widest.2,
                        shortest,
                        if widest.0 > 1e-7 || shortest.as_ref().is_some_and(|s| s.0 < 1e-5) {
                            ": open or too short for an edge"
                        } else {
                            ": closed"
                        }
                    );
                }
            }
        }
        Some(RegionSet {
            keys: chosen
                .iter()
                .map(|&i| regions[i].profile.key.to_string())
                .collect(),
            guess: false,
            area: chosen.iter().map(|&i| regions[i].area).sum(),
            parts: chosen
                .iter()
                .map(|&i| (regions[i].centroid, regions[i].area))
                .collect(),
            probe: None,
            measured: false,
            exact,
            inferred: false,
            slivers: Vec::new(),
            side: None,
        })
    }

    /// Of a decoded profiles' set that is not exact, the regions the
    /// stored design's bodies fill where this extrusion put material: a
    /// point inside each region, at one of [`FILLED_DEPTHS`] off the sketch plane, is
    /// in the stored bodies but not in the replay's bodies before the item.
    /// The side of the plane where more of them are is the extrusion's.
    /// (Where no region has any there, across the extrusion's own reach:
    /// [`beyond_what_was_there`], mitcad#7117.)
    /// For a join or a new body; for a cut, the regions it emptied: at
    /// depths across its reach (`reach`, mm, when a distance gives it, else
    /// [`CUT_DEPTHS`]), the replay's bodies before the item have material
    /// at one of them at least and the stored bodies at none of those (a
    /// later shallower pocket in another of the sketch's regions keeps
    /// material below its floor, which tells it from a deeper cut's). Where
    /// the stored bodies are known and
    /// the item asks for it (`_profile_by_stored_bodies`: a file without a
    /// step-by-step history whose sketch has a curve ending inside another,
    /// mitcad#2930, a sprocket's slot and holes of its other teeth, is no
    /// set of even-odd regions; or whose sketch another feature uses too,
    /// each taking some of its regions); None where it keeps every region,
    /// drops all, or cannot tell. A cut's walls stand for its regions only
    /// where a later item may have emptied one of the others (`later`,
    /// [`Importer::may_remove_after`]): a region the material test gives
    /// besides them joins them where no later item empties material
    /// anywhere and no later cut's wall lies in it as deep as it was
    /// emptied.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn filled_set(
        &mut self,
        set: &RegionSet,
        sketch: i64,
        operation: &str,
        reach: Option<f64>,
        join_too: bool,
        all: bool,
        walls: &[[f64; 3]],
        later: &LaterRemovals,
    ) -> Option<RegionSet> {
        self.cut_both_sides = false;
        // With a step-by-step history its states settle the regions.
        let cut = operation == "cut";
        // (A cut's chosen among all the sketch's regions, so is a join's
        // or a new body's where the loop took one: the tip of a bar whose
        // first extrusion of a shared sketch is the bar; so is a later use
        // of a shared sketch's where the item asks, `all`.)
        let among_all = cut || set.keys.len() < 2 || all;
        // An addition whose loop took two or more regions also takes the
        // regions outside its loop that the stored bodies fill, where no
        // later item adds material (their material can come from it
        // alone): a plate's outline whose loop took a hole for material
        // and left a lobe out (mitcad#2930). Its loop's own regions stay
        // as they were.
        let add_outside = !cut && !among_all && !later.adds;
        // A join's or new body's two or more regions only where the item
        // asks (`join_too`): a region a later cut takes through shows no
        // material in the stored bodies. (An item after the history's last
        // state has no state to settle them: as without a history.)
        if (self.oracle.enabled && !self.past_states)
            || (set.exact && !all)
            || !matches!(operation, "join" | "new_body" | "cut")
            || (!among_all && !join_too && !add_outside)
        {
            return None;
        }
        let mut depths: Vec<f64> = match (cut, reach) {
            (false, _) => FILLED_DEPTHS.to_vec(),
            (true, Some(d)) if d > 1e-6 => depths_across(d),
            (true, _) => CUT_DEPTHS.to_vec(),
        };
        let info = self.sketches.get(&sketch)?;
        let output = self.doc.sketch_output(info.uid)?;
        let (regions, parent) = with_face_pieces(&output.region_info, output.own.earlier());
        // (Looked at from where the extrusion starts.)
        let frame = self.at_region_start(output.frame);
        // A cut's own walls on the stored bodies (`walls`: points in the
        // space it emptied, beside each, mm): the regions they lie in, which
        // stand for its regions below where they hold every region of the
        // loop the stored bodies' material gives it (a later cut empties
        // another region too; a later deeper cut in one of its regions, or a
        // wall the walls' reading misses, leaves them short).
        let mut by_walls: Vec<usize> = Vec::new();
        // The regions a wall point itself lies in (before a cut through all
        // adds the loop's).
        let mut wall_point_regions: Vec<usize> = Vec::new();
        // The regions across one of the cut's walls from its wall point.
        let mut across: Vec<usize> = Vec::new();
        // The regions with their true arcs, for wall points close beside
        // them (none needed without walls, mitcad#7117).
        let walled = !walls.is_empty()
            || !later.hole_walls.is_empty()
            || later.cuts.iter().any(|(walls, _)| !walls.is_empty());
        let fine: Vec<Vec<Vec<[f64; 2]>>> = if walled {
            regions.iter().map(fine_loops).collect()
        } else {
            Vec::new()
        };
        if cut {
            let in_loop = |i: usize| set.keys.contains(&regions[i].profile.key.to_string());
            let shapes: Vec<Shape> = fine
                .iter()
                .filter_map(|l| l.split_first().map(|(outer, holes)| (&outer[..], holes)))
                .collect();
            for w in walls {
                let d: [f64; 3] = std::array::from_fn(|i| w[i] - frame.origin[i]);
                let along = |a: [f64; 3]| d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
                let p = [along(frame.x_axis), along(frame.y_axis)];
                across.extend(across_a_wall(&shapes, p));
                if let Some(i) = (0..fine.len()).find(|&i| in_loops(&fine[i], p))
                    && !by_walls.contains(&i)
                {
                    by_walls.push(i);
                }
            }
            // A cut through all keeps the loop's regions too (three jig
            // parts' through cut, see below).
            wall_point_regions = by_walls.clone();
            if reach.is_none() && !by_walls.is_empty() {
                for i in (0..regions.len()).filter(|&i| in_loop(i)) {
                    if !by_walls.contains(&i) {
                        by_walls.push(i);
                    }
                }
            }
            if crate::tracing() && !walls.is_empty() {
                eprintln!(
                    "import: [{:.2}] the cut's walls lie in {} regions ({:?})",
                    crate::trace_clock(),
                    by_walls.len(),
                    by_walls
                        .iter()
                        .map(|&i| regions[i].area)
                        .collect::<Vec<_>>()
                );
            }
        }
        // A cut's among all the sketch's regions (the loop's even-odd ones
        // need not hold those it emptied).
        let chosen: Vec<usize> = (0..regions.len())
            .filter(|&i| {
                among_all || add_outside || set.keys.contains(&regions[i].profile.key.to_string())
            })
            .collect();
        let inner = interior_points(&regions);
        let moved = self.region_moved;
        let finals = stored_shapes(&mut self.oracle, self.doc.kernel(), moved)?;
        if finals.is_empty() {
            return None;
        }
        let kernel = self.doc.kernel();
        let current: Vec<&K::Shape> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| b.shape)
            .collect();
        let normal = self.region_along.unwrap_or_else(|| geom::normal(&frame));
        // Whether the points `depths` along the normal from each of
        // `starts`, and against it, are in any of the bodies (`[along,
        // against]`, depth by depth: the point of depth `d` from start `j`
        // at `d * starts.len() + j`).
        // Body by body until the item's time is over (mitcad#5048: one
        // body's crossings took 140 s, and the item's definitions were then
        // refused unevaluated): then the stored bodies tell nothing here.
        let inside_any = |shapes: &[&K::Shape],
                          starts: &[[f64; 3]],
                          depths: &[f64]|
         -> Option<[Vec<bool>; 2]> {
            let size = starts.len() * depths.len();
            let mut out = [vec![false; size], vec![false; size]];
            for shape in shapes {
                if self.past_deadline() {
                    if crate::tracing() {
                        eprintln!(
                            "import:   [{:.2}] the item's time is over: the regions are not read by the bodies",
                            crate::trace_clock()
                        );
                    }
                    return None;
                }
                let found = inside_both_ways(kernel, shape, starts, normal, depths)?;
                for (way, found) in found.into_iter().enumerate() {
                    out[way].iter_mut().zip(found).for_each(|(a, b)| *a |= b);
                }
            }
            Some(out)
        };
        let finals: Vec<&K::Shape> = finals.iter().collect();
        // The regions looked at and the points over each, not its interior
        // point alone (see below), the same on both sides.
        let at: Vec<usize> = chosen
            .iter()
            .copied()
            .filter(|&i| inner[i].is_some())
            .collect();
        let samples: Vec<Vec<[f64; 2]>> = at
            .iter()
            .map(|&i| region_samples(&regions[i], inner[i]))
            .collect();
        let flat: Vec<(usize, [f64; 2])> = samples
            .iter()
            .enumerate()
            .flat_map(|(k, s)| s.iter().map(move |&p| (k, p)))
            .collect();
        let starts: Vec<[f64; 3]> = flat.iter().map(|&(_, p)| frame.point(p)).collect();
        if crate::tracing() {
            eprintln!(
                "import: [{:.2}] the regions by the stored bodies: {} regions, {} points at {} depths, {} bodies before, {} stored",
                crate::trace_clock(),
                at.len(),
                starts.len(),
                depths.len(),
                current.len(),
                finals.len()
            );
        }
        // Every depth's points on both sides at once, along one line through
        // each sample (`inside_both_ways`, mitcad#2929, mitcad#4970), each
        // set of bodies crossed once. The second set only at the samples
        // whose points the first has material at: what a cut emptied is
        // where there was material before it, and an addition's new material
        // where the stored bodies have it (mitcad#4970: a cut's regions over
        // a stored body of 1044 faces crossed it at every sample, 12 to 35 s
        // a cut).
        let (first, second) = if cut {
            (&current, &finals)
        } else {
            (&finals, &current)
        };
        // (Each set's crossings timed apart, mitcad#2930: the bodies before
        // a cut after an earlier cut of the sketch are no plain block.)
        let (first_step, second_step) = if cut {
            ("the bodies before crossed", "the stored bodies crossed")
        } else {
            ("the stored bodies crossed", "the bodies before crossed")
        };
        // The bodies before the item and the stored ones at `depths`.
        type Inside = [Vec<bool>; 2];
        let look = |depths: &[f64]| -> Option<(Inside, Inside)> {
            let first_in = crate::timed_step(first_step, || inside_any(first, &starts, depths))?;
            let n = starts.len();
            let size = n * depths.len();
            let wanted: Vec<usize> = (0..n)
                .filter(|&j| {
                    (0..depths.len()).any(|d| first_in[0][d * n + j] || first_in[1][d * n + j])
                })
                .collect();
            let mut second_in = [vec![false; size], vec![false; size]];
            if !wanted.is_empty() {
                let some: Vec<[f64; 3]> = wanted.iter().map(|&j| starts[j]).collect();
                let found = crate::timed_step(second_step, || inside_any(second, &some, depths))?;
                let m = some.len();
                for way in 0..2 {
                    for d in 0..depths.len() {
                        for (k, &j) in wanted.iter().enumerate() {
                            second_in[way][d * n + j] = found[way][d * m + k];
                        }
                    }
                }
            }
            if crate::tracing() {
                eprintln!(
                    "import: [{:.2}] the bodies {} crossed at {} of the {n} points",
                    crate::trace_clock(),
                    if cut { "stored" } else { "before" },
                    wanted.len()
                );
            }
            Some(if cut {
                (first_in, second_in)
            } else {
                (second_in, first_in)
            })
        };
        let (mut before_both, mut stored_both) = look(&depths)?;
        // An addition that starts inside material that was there before it:
        // looked at across its own reach ([`beyond_what_was_there`]).
        let across_reach = beyond_what_was_there(cut, reach, &before_both, &stored_both);
        let through_earlier = across_reach.is_some();
        if let Some(across) = across_reach {
            if crate::tracing() {
                eprintln!(
                    "import:   no new material near the sketch: looked at across its reach, {} depths to {:.2} mm",
                    across.len(),
                    across.iter().fold(0.0_f64, |m, &d| m.max(d))
                );
            }
            (before_both, stored_both) = look(&across)?;
            depths = across;
        }
        // Per side: how many regions have new material there (the side's
        // evidence), and the regions the stored bodies fill there at all.
        let mut best: Option<CutSide> = None;
        let mut best_side = 1.0;
        // Each side's evidence and regions, for a cut both ways.
        let mut sides: Vec<(usize, Vec<usize>)> = Vec::new();
        for (way, side) in [(0, 1.0), (1, -1.0)] {
            // At any of the depths: a later cut (a pocket) may have taken
            // the material away near the plane, not all the way.
            let mut filled = vec![false; at.len()];
            let mut new = vec![false; at.len()];
            // A cut's regions: the shallowest and deepest depths at which
            // one of their points had material before it and has none in
            // the stored bodies (mm).
            let mut emptied: HashMap<usize, (f64, f64)> = HashMap::new();
            // A cut's regions whose every point with material before it
            // keeps material in the stored bodies.
            let mut kept_whole: Vec<usize> = Vec::new();
            let mut partly: PartlyEmptied = HashMap::new();
            let mut vacant: Vec<usize> = Vec::new();
            if !cut {
                // Points over each region, not its interior point alone: a
                // later cut (a bar's lightening holes, a pocket) may have
                // taken the material away where one point lies; a quarter
                // of them in the stored bodies at any depth fills it, and a
                // quarter there and empty before the item makes it new
                // (mitcad#2930: a bar's outline whose interior point fell in
                // a later hole was left out, the bar never built).
                let mut stored_at = vec![false; flat.len()];
                let mut new_at = vec![false; flat.len()];
                let (stored, before) = (&stored_both[way], &before_both[way]);
                for d in 0..depths.len() {
                    for j in 0..flat.len() {
                        let at = d * flat.len() + j;
                        stored_at[j] |= stored[at];
                        new_at[j] |= stored[at] && !before[at];
                    }
                }
                for (k, s) in samples.iter().enumerate() {
                    let mine: Vec<usize> = (0..flat.len()).filter(|&j| flat[j].0 == k).collect();
                    let quarter = |hits: usize| hits * 4 >= s.len().max(1);
                    let (hits, fresh) = (
                        mine.iter().filter(|&&j| stored_at[j]).count(),
                        mine.iter().filter(|&&j| new_at[j]).count(),
                    );
                    new[k] = quarter(fresh);
                    // (Where it starts inside earlier material, that fills
                    // a region near the sketch whether it took it or not.)
                    filled[k] = if through_earlier {
                        new[k]
                    } else {
                        quarter(hits)
                    };
                    if crate::tracing() {
                        eprintln!(
                            "import:   region of {:.1} mm2 side {side}: {hits} of {} points in the stored bodies, {fresh} new",
                            regions[at[k]].area,
                            s.len()
                        );
                    }
                }
            }
            if cut {
                // Emptied: the regions the cut takes, its evidence too. At
                // points over each region (one may reach beyond the body):
                // some have material before it, and fewer than half of
                // those keep material in the stored bodies (a later blend
                // adds some along its walls and floor; a region the cut
                // left, or a shallower pocket's below its floor, keeps it
                // at nearly every point).
                let mut had = vec![false; flat.len()];
                let mut kept = vec![false; flat.len()];
                // (Each point where it was first found emptied.)
                let mut empty_at: Vec<Option<[f64; 3]>> = vec![None; flat.len()];
                // Every depth's points, taken depth by depth below as
                // before.
                let direction = geom::scale(normal, side);
                let point_at = |at: usize| {
                    let (depth, j) = (depths[at / flat.len()], at % flat.len());
                    geom::add(starts[j], geom::scale(direction, depth))
                };
                let before = &before_both[way];
                // The stored bodies only where there was material (crossed
                // at those samples alone, above).
                let with: Vec<usize> = (0..before.len()).filter(|&at| before[at]).collect();
                let stored: Vec<bool> = with.iter().map(|&at| stored_both[way][at]).collect();
                // (`with` runs depth by depth, as the loop over the depths
                // did.)
                for (&at_point, s) in with.iter().zip(&stored) {
                    let depth = depths[at_point / flat.len()];
                    let j = at_point % flat.len();
                    had[j] = true;
                    kept[j] |= *s;
                    if !*s {
                        empty_at[j].get_or_insert(point_at(at_point));
                        let e = emptied.entry(at[flat[j].0]).or_insert((depth, depth));
                        *e = (e.0.min(depth), e.1.max(depth));
                    }
                }
                for k in 0..at.len() {
                    let mine = (0..flat.len()).filter(|&j| flat[j].0 == k);
                    let with = mine.clone().filter(|&j| had[j]).count();
                    let left = mine.filter(|&j| had[j] && kept[j]).count();
                    new[k] = with > 0 && left * 2 < with;
                    if with == 0 {
                        vacant.push(at[k]);
                    }
                    if with > 0 && left == with {
                        kept_whole.push(at[k]);
                    }
                    if left > 0 && left < with {
                        let mine = (0..flat.len()).filter(|&j| flat[j].0 == k);
                        partly.insert(
                            at[k],
                            mine.filter(|&j| had[j] && !kept[j])
                                .filter_map(|j| empty_at[j])
                                .collect(),
                        );
                    }
                    if crate::tracing() {
                        eprintln!(
                            "import:   cut region of {:.1} mm2 side {side}: {with} of {} points with material before, {left} of them kept",
                            regions[at[k]].area,
                            samples[k].len()
                        );
                    }
                    // The loop's regions with no material there before it
                    // (a hole drilled earlier) stay: cutting them changes
                    // nothing here, and a pattern's copies of the cut need
                    // them where there is material.
                    // A cut through all keeps every region of the loop: its
                    // depths do not tell a region it emptied from one an
                    // earlier pocket left a floor in (three jig parts whose
                    // through cut the stored bodies show material under,
                    // which the file's result has not).
                    let in_loop = set.keys.contains(&regions[at[k]].profile.key.to_string());
                    filled[k] = new[k] || (in_loop && (with == 0 || reach.is_none()));
                }
            }
            let evidence = new.iter().filter(|n| **n).count();
            let made: Vec<usize> = at
                .iter()
                .zip(&filled)
                .filter(|(_, f)| **f)
                .map(|(&i, _)| i)
                .collect();
            if crate::tracing() {
                eprintln!(
                    "import: filled regions side {side}: {} of {}, {evidence} with new material ({:?})",
                    made.len(),
                    chosen.len(),
                    made.iter().map(|&i| regions[i].area).collect::<Vec<_>>()
                );
            }
            sides.push((evidence, made.clone()));
            if best.as_ref().is_none_or(|(e, ..)| evidence > *e) {
                best = Some((evidence, made, emptied, kept_whole, partly, vacant));
                best_side = side;
            }
        }
        let (evidence, mut made, emptied, kept_whole, partly, vacant) = best?;
        // A region the stored bodies keep whole across one of the cut's own
        // walls was not cut: cut too, it would have left no wall between the
        // two, whatever later items add (mitcad#6526: NIST's CTC 4, whose
        // slanted cut through all took the material on both sides of its
        // wall, the loop holding the region it left).
        let left = |i: &usize| {
            across.contains(i) && kept_whole.contains(i) && !wall_point_regions.contains(i)
        };
        if crate::tracing() {
            for &i in made.iter().filter(|&&i| left(&i)) {
                eprintln!(
                    "import:   region of {:.1} mm2 lies across the cut's wall and is kept: not cut",
                    regions[i].area
                );
            }
        }
        made.retain(|i| !left(i));
        by_walls.retain(|i| !left(i));
        // Both sides emptied alike: the cut went both ways.
        self.cut_both_sides =
            cut && evidence > 0 && matches!(&sides[..], [(a, x), (b, y)] if a == b && x == y);
        // A later cut with a wall in the region, seen along this cut, whose
        // reach is not known or spans the depths over which the region was
        // emptied, may have emptied it (a 3.4 mm rebate does not empty a
        // region through a 10 mm bar).
        // (`clear`: only the later cuts with nothing before them that may
        // empty material anywhere.)
        let reached_by = |i: usize, clear: bool| {
            let (lo, hi) = emptied.get(&i).copied().unwrap_or((0.0, 0.0));
            later.cuts.iter().enumerate().any(|(k, (walls, reach))| {
                !(clear && later.anywhere_before.get(k).copied().unwrap_or(true))
                    && reach.is_none_or(|r| r + 0.5 >= hi - lo)
                    && walls.iter().any(|w| {
                        let d: [f64; 3] = std::array::from_fn(|k| w[k] - frame.origin[k]);
                        let along = |a: [f64; 3]| d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
                        let p = [along(frame.x_axis), along(frame.y_axis)];
                        in_loops(&fine[i], p)
                    })
            })
        };
        let reached = |i: usize| reached_by(i, false);
        // A later hole or pattern of holes with a wall in the region.
        let hole_reached = |i: usize| {
            later.hole_walls.iter().flatten().any(|w| {
                let d: [f64; 3] = std::array::from_fn(|k| w[k] - frame.origin[k]);
                let along = |a: [f64; 3]| d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
                let p = [along(frame.x_axis), along(frame.y_axis)];
                in_loops(&fine[i], p)
            })
        };
        // The loop's own regions as they were (those the stored bodies fill
        // where the item asks, else all), and those outside it the stored
        // bodies fill; none outside: the loop's choice stands.
        let made = if add_outside {
            let in_loop = |i: usize| set.keys.contains(&regions[i].profile.key.to_string());
            let outside: Vec<usize> = made.iter().copied().filter(|&i| !in_loop(i)).collect();
            // A region of its loop the stored bodies leave empty on both
            // sides, where nothing after it empties material, is not the
            // file's: kept, it stays a body of its own the file has not
            // (mitcad#2930: a hook's extrusion whose loop took a circle's
            // region too, a disc the stored body has no point of). Later
            // cuts whose walls are known count only where a wall of theirs
            // lies in the region (mitcad#2929: a flange's extrusion whose
            // loop took its bore's disc, its pattern of holes drilled
            // further out).
            let empty_own = loop_regions_left_empty(
                regions.len(),
                &in_loop,
                |i| inner[i].is_some() && !reached(i) && !hole_reached(i),
                &sides,
                !later.unwalled && !cut,
            );
            if outside.is_empty() && !join_too && empty_own.is_empty() {
                return None;
            }
            if crate::tracing() && !empty_own.is_empty() {
                eprintln!(
                    "import: regions of the loop the stored bodies leave empty, left out: {:?}",
                    empty_own
                        .iter()
                        .map(|&i| regions[i].area)
                        .collect::<Vec<_>>()
                );
            }
            let own: Vec<usize> = if join_too {
                made.iter().copied().filter(|&i| in_loop(i)).collect()
            } else {
                (0..regions.len())
                    .filter(|&i| in_loop(i) && !empty_own.contains(&i))
                    .collect()
            };
            if crate::tracing() && !outside.is_empty() {
                eprintln!(
                    "import: regions outside the loop the stored bodies fill: {:?}",
                    outside.iter().map(|&i| regions[i].area).collect::<Vec<_>>()
                );
            }
            own.into_iter().chain(outside).collect()
        } else {
            made
        };
        // The walls' regions where they hold every region of the loop the
        // material gives it, but those a later cut reached (a bar's oil
        // slot cut later through the regions of an earlier pocket's sketch
        // it lies over, mitcad#2930).
        if crate::tracing() && !by_walls.is_empty() {
            for &i in made.iter().filter(|i| !by_walls.contains(i)) {
                eprintln!(
                    "import:   region of {:.1} mm2 not walled: in the loop {}, emptied {:?}, a later cut reached it: {}",
                    regions[i].area,
                    set.keys.contains(&regions[i].profile.key.to_string()),
                    emptied.get(&i),
                    reached(i)
                );
            }
        }
        // (Where the material test tells nothing on either side, the walls
        // alone: a bar's shallow slot cut whose loop held three slots, two
        // of them pocketed before, cut all three 0.1 mm deeper, mitcad#2930.)
        // (A piece the face's edges cut out of a walled area counts as
        // walled: a bar's slot cut whose walled area's two pieces blocked
        // the walls, so it also took the slot's other half a later cut
        // reaches, mitcad#2930.)
        let walled_or_piece =
            |i: usize| by_walls.contains(&i) || parent[i].is_some_and(|a| by_walls.contains(&a));
        // (A region a later cut reaches as deep as it was emptied is that
        // cut's also where a hole or pattern of holes after that cut could
        // empty material anywhere: what comes after the later cut does not
        // see whether this one took the region. Three slots of one sketch
        // cut by three cuts, one each at its own depth, a pattern of holes
        // after them: each cut took all three, the last then nothing new
        // and the next choice deepened the first slot by 0.1 mm. Not where
        // such an item comes between: a hole on the wall this cut made in
        // the region, before a deeper cut there, mitcad#2930.)
        // (Nor does a region of the loop with no material before the cut,
        // beyond the body or taken by an earlier cut: cutting it changes
        // nothing here, unless a later pattern copies the cut, whose copies
        // may need it. A bar's three slots cut one per cut, its loop also
        // holding the area beside the body: each cut took them all,
        // mitcad#2930.)
        let use_walls = !by_walls.is_empty()
            && (evidence == 0
                || made
                    .iter()
                    .filter(|&&i| set.keys.contains(&regions[i].profile.key.to_string()))
                    .all(|&i| {
                        walled_or_piece(i)
                            || reached_by(i, true)
                            || (later.copies.is_empty() && vacant.contains(&i))
                    }));
        if evidence == 0 && !use_walls {
            return None;
        }
        let made = if use_walls {
            if crate::tracing() {
                eprintln!("import: the cut's regions by its walls");
            }
            // With nothing after it that empties material, a region the
            // material test gives besides the walls' was emptied by this
            // cut: one between two walled ones, whose walls the file no
            // longer has, both sides being empty (mitcad#2930: a bar end's
            // face between two notches, which stayed as a body of its own).
            let mut walled = by_walls.clone();
            // An emptied region bounded by the very curves of a walled one:
            // the other piece of one shape another curve splits (a hole's
            // circle the tip's outline crosses: its wall point lies in one
            // half), emptied with it.
            let curves_of = |i: usize| -> std::collections::BTreeSet<String> {
                regions[i]
                    .profile
                    .key
                    .segments()
                    .map(|s| s.curve.to_string())
                    .collect()
            };
            if evidence > 0 {
                let twins: Vec<usize> = made
                    .iter()
                    .copied()
                    .filter(|&i| {
                        !walled.contains(&i) && walled.iter().any(|&w| curves_of(w) == curves_of(i))
                    })
                    .collect();
                walled.extend(twins);
            }
            if !later.anywhere && evidence > 0 {
                for i in made {
                    if crate::tracing() && !walled.contains(&i) {
                        eprintln!(
                            "import:   region of {:.1} mm2 besides the walls': emptied {:?}, a later cut reached it: {}",
                            regions[i].area,
                            emptied.get(&i),
                            reached(i)
                        );
                    }
                    if !walled.contains(&i) && (later.none() || !reached(i)) {
                        walled.push(i);
                    }
                }
            }
            walled
        } else if cut && !by_walls.is_empty() && !later.anywhere {
            // Not by the walls alone, but a region no wall lies in that a
            // later cut reaches is that cut's (a bar's slot cut took the
            // slot's other half, which its next cut makes 3.5 mm
            // shallower, mitcad#2930).
            made.into_iter()
                .filter(|&i| walled_or_piece(i) || !reached(i))
                .collect()
        } else {
            made
        };
        // A cut through all keeps the loop's regions (three jig parts',
        // whose stored bodies show material a later item put back under a
        // region the file cut); not one no wall point lies in that keeps
        // its material whole in the stored bodies where nothing after the
        // cut adds material and its material test tells the cut's side
        // (mitcad#2930: bar tips' through cut of two holes, one of them
        // split by the tip's outline, took the outline's region too).
        let made: Vec<usize> = made
            .into_iter()
            .filter(|i| {
                !(cut
                    && reach.is_none()
                    && evidence > 0
                    && !later.adds
                    && kept_whole.contains(i)
                    && !wall_point_regions.contains(i))
            })
            .collect();
        // A region no wall of the cut lies in that the stored bodies empty
        // only in part, every emptied point of which a copy of the cut by a
        // later circular pattern explains (rotated back, it lies in one of
        // the regions the cut empties whole), is the copies' (mitcad#2930:
        // a sprocket's tooth gap cut, copied round by a pattern, took the
        // ring of teeth around it, the other gaps emptied in it by the
        // copies; its teeth were cut away).
        let whole: Vec<usize> = made
            .iter()
            .copied()
            .filter(|i| !partly.contains_key(i))
            .collect();
        let copied = |i: usize| {
            let Some(points) = partly.get(&i) else {
                return false;
            };
            !points.is_empty()
                && !whole.is_empty()
                && points.iter().all(|&p| {
                    later.copies.iter().any(|(origin, axis, angles)| {
                        angles.iter().any(|&angle| {
                            let q = rotated(p, *origin, *axis, -angle);
                            let d: [f64; 3] = std::array::from_fn(|k| q[k] - frame.origin[k]);
                            let along = |a: [f64; 3]| d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
                            let s = [along(frame.x_axis), along(frame.y_axis)];
                            whole.iter().any(|&r| {
                                in_polygon(&regions[r].outline, s)
                                    && !regions[r].holes.iter().any(|h| in_polygon(h, s))
                            })
                        })
                    })
                })
        };
        let made: Vec<usize> = made
            .into_iter()
            .filter(|&i| {
                let theirs = !walled_or_piece(i) && copied(i);
                if theirs && crate::tracing() {
                    eprintln!(
                        "import:   region of {:.1} mm2 emptied by a later pattern's copies of the cut",
                        regions[i].area
                    );
                }
                !theirs
            })
            .collect();
        // An addition's area the face's edges cut into pieces, one of which
        // the stored bodies leave empty on both sides while another is
        // filled, where nothing after it empties material: its filled
        // pieces, not the area (mitcad#2929: three plates' 1.6 mm pad
        // whose outline reached over a hole of the imported body, the
        // piece over the hole empty in the stored bodies).
        let split = areas_with_empty_pieces(
            &made,
            &parent,
            |i| inner[i].is_some(),
            &sides,
            !cut && later.none(),
        );
        if crate::tracing() && !split.is_empty() {
            eprintln!(
                "import: areas with a piece the stored bodies leave empty, taken as their filled pieces: {:?}",
                split.iter().map(|&i| regions[i].area).collect::<Vec<_>>()
            );
        }
        let made: Vec<usize> = made.into_iter().filter(|i| !split.contains(i)).collect();
        // A piece the face's edges cut out of an area it took as a whole
        // goes with the area.
        let made: Vec<usize> = made
            .iter()
            .copied()
            .filter(|&i| parent[i].is_none_or(|a| !made.contains(&a)))
            .collect();
        // A corner another curve of the sketch cuts off one of the cut's
        // regions, kept whole in the stored bodies as a later fillet filled
        // it: the edge that fillet rounded stands at its corner, where the
        // body has none unless the cut took it ([`rounded_corner`],
        // mitcad#7117: a window's 0.1 mm2 corner beyond a line across it,
        // the fillet's edge missing in the replay).
        let filled: Vec<usize> = if cut && evidence > 0 {
            let flat = |p: [f64; 3]| {
                let d = geom::sub(p, frame.origin);
                [geom::dot(d, frame.x_axis), geom::dot(d, frame.y_axis)]
            };
            let corners = later.rounded_along(&frame, normal);
            let own_walls: Vec<[f64; 2]> = walls.iter().map(|w| flat(*w)).collect();
            let taken: Vec<&Region> = made.iter().map(|&i| &regions[i]).collect();
            kept_whole
                .iter()
                .copied()
                .filter(|&i| {
                    parent[i].is_none()
                        && !made.contains(&i)
                        && !by_walls.contains(&i)
                        && rounded_corner(&regions[i], &taken, &corners, Some(&own_walls))
                })
                .collect()
        } else {
            Vec::new()
        };
        if crate::tracing() && !filled.is_empty() {
            eprintln!(
                "import: corners of the cut's regions a later fillet filled again: {:?}",
                filled.iter().map(|&i| regions[i].area).collect::<Vec<_>>()
            );
        }
        let made: Vec<usize> = made.into_iter().chain(filled).collect();
        // Nothing new: none, every region it looked at (of the loop's), or
        // the loop's own.
        let loops_own = made.len() == set.keys.len()
            && made
                .iter()
                .all(|&i| set.keys.contains(&regions[i].profile.key.to_string()));
        if crate::tracing() {
            eprintln!(
                "import: [{:.2}] regions by the stored bodies: {:?} (later: anywhere {}, adds {}, {} cuts)",
                crate::trace_clock(),
                made.iter().map(|&i| regions[i].area).collect::<Vec<_>>(),
                later.anywhere,
                later.adds,
                later.cuts.len()
            );
        }
        if made.is_empty() || (!among_all && made.len() == chosen.len()) || loops_own {
            return None;
        }
        // (The side only where the other side's evidence is less.)
        let side = sides
            .iter()
            .zip([1.0, -1.0])
            .all(|((e, _), s)| s == best_side || *e < evidence)
            .then_some(best_side)
            .filter(|_| evidence > 0);
        Some(RegionSet {
            side,
            keys: made
                .iter()
                .map(|&i| regions[i].profile.key.to_string())
                .collect(),
            guess: false,
            area: made.iter().map(|&i| regions[i].area).sum(),
            parts: made
                .iter()
                .map(|&i| (regions[i].centroid, regions[i].area))
                .collect(),
            probe: None,
            measured: false,
            exact: false,
            inferred: false,
            slivers: Vec::new(),
        })
    }

    /// Whether a cut, on the bodies as they are, clearly takes material
    /// from them (mitcad#4970): then it does not leave them as they are,
    /// which is what [`Importer::on_base`] accepts, and its definition need
    /// not be evaluated to tell. Only a plain extrusion's cut is looked at
    /// (sketch regions, a distance to one side, nothing else); any other
    /// definition is evaluated as before. Points over each region, kept off
    /// its sampled outline by more than its arcs' sampling can stray from
    /// them, at two depths inside the cut's reach: it clearly takes
    /// material where the bodies hold at least a quarter of the volume its
    /// points stand for, and that is far beyond what leaves a body the same
    /// ([`crate::history::EXACT`] of `volume`, the bodies' volume). (A
    /// stored body of 1044 faces after a fallback: each such cut took 10 to
    /// 25 s to evaluate, the item's minute went to two of them, and the
    /// item was skipped.)
    pub(crate) fn cut_takes_material(&self, candidate: &Candidate, volume: f64) -> bool {
        let [def] = candidate.defs.as_slice() else {
            return false;
        };
        let plain = |v: &Value, keys: &[&str]| {
            v.as_object()
                .is_some_and(|o| o.keys().all(|k| keys.contains(&k.as_str())))
        };
        if def["type"] != "extrude"
            || def["operation"] != "cut"
            || def["extent"]["type"] != "distance"
            || !plain(def, &["type", "operation", "extent", "flip", "profiles"])
            || !plain(&def["extent"], &["type", "distance"])
        {
            return false;
        }
        let Some(distance) = def["extent"]["distance"]
            .as_f64()
            .filter(|d| d.is_finite() && d.abs() > 1e-6)
        else {
            return false;
        };
        let Some(profiles) = def["profiles"].as_array().filter(|p| !p.is_empty()) else {
            return false;
        };
        let Some(sketch) = profiles[0]["sketch"].as_str() else {
            return false;
        };
        let mut keys: Vec<&str> = Vec::new();
        for p in profiles {
            match (p["sketch"].as_str(), p["region"].as_str()) {
                (Some(s), Some(key)) if s == sketch && plain(p, &["sketch", "region"]) => {
                    keys.push(key)
                }
                _ => return false,
            }
        }
        let Some(info) = self.sketches.values().find(|i| i.uid.to_string() == sketch) else {
            return false;
        };
        let Some(output) = self.doc.sketch_output(info.uid) else {
            return false;
        };
        let (regions, _) = with_face_pieces(&output.region_info, output.own.earlier());
        let mut chosen: Vec<Region> = Vec::new();
        for key in keys {
            match regions.iter().find(|r| r.profile.key.to_string() == key) {
                Some(r) => chosen.push(r.clone()),
                None => return false,
            }
        }
        let frame = output.frame;
        // The extrusion's direction: the sketch normal, reversed by `flip`
        // and by a negative distance.
        let reversed = def["flip"].as_bool().unwrap_or(false) != (distance < 0.0);
        let along = geom::scale(geom::normal(&frame), if reversed { -1.0 } else { 1.0 });
        let reach = distance.abs();
        let inner = interior_points(&chosen);
        let samples: Vec<Vec<[f64; 2]>> = chosen
            .iter()
            .zip(&inner)
            .map(|(r, &inside)| tool_samples(&r.outline, &r.holes, inside))
            .collect();
        // At most this many points in all (each region's taken evenly).
        const MOST: usize = 160;
        let total: usize = samples.iter().map(Vec::len).sum();
        if total == 0 {
            return false;
        }
        let stride = total.div_ceil(MOST);
        let depths = [0.3 * reach, 0.7 * reach];
        let mut points: Vec<[f64; 3]> = Vec::new();
        let mut owner: Vec<usize> = Vec::new();
        for (k, s) in samples.iter().enumerate() {
            for &p in s.iter().step_by(stride) {
                for d in depths {
                    points.push(geom::add(frame.point(p), geom::scale(along, d)));
                    owner.push(k);
                }
            }
        }
        let kernel = self.doc.kernel();
        let mut inside = vec![false; points.len()];
        for body in crate::body_scope::bodies(self.doc) {
            let Ok(found) = kernel.points_inside(body.shape, &points) else {
                return false;
            };
            if found.len() != points.len() {
                return false;
            }
            inside.iter_mut().zip(found).for_each(|(a, b)| *a |= b);
        }
        // Each region's area, points and points in the material.
        let counts: Vec<(f64, usize, usize)> = chosen
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let mine = (0..points.len()).filter(|&i| owner[i] == k);
                (
                    r.area,
                    mine.clone().count(),
                    mine.filter(|&i| inside[i]).count(),
                )
            })
            .collect();
        let takes = takes_material(&counts, reach, volume);
        if crate::tracing() {
            eprintln!(
                "import:   [{:.2}] the cut's tool: {} of {} points in the material of bodies of {volume:.1} mm3: {}",
                crate::trace_clock(),
                inside.iter().filter(|i| **i).count(),
                points.len(),
                if takes {
                    "it takes material"
                } else {
                    "evaluated"
                }
            );
        }
        takes
    }

    /// A full-turn revolution's regions the stored design's bodies fill
    /// (the `.sldprt` import's `_profile_by_stored_bodies`, mitcad#2930: a
    /// tool holder's ring drawn as a rectangle on its outline's edge, a
    /// region of its own the replay's first choice left out). Without a
    /// state to settle them: the regions a quarter of whose points, turned
    /// about the axis (`axis`, the revolve's definition) to any of four
    /// angles, lie in the final bodies, where no later item adds material.
    /// A `cut`'s are the regions it emptied: fewer than half of their turned
    /// points in the bodies before it are still in the final ones (NIST's
    /// FTC 6: a half circle on a face turned about its straight side, where
    /// the replay's first choice was the rest of the face, mitcad#2930).
    /// Where a later item adds material, which the stored bodies' then need
    /// not be the revolution's: the regions beside whose boundary it left a
    /// wall of its own (`walls`: points in its material just off its own
    /// stored faces, mm, turned about the axis onto the sketch; mitcad#7117: two
    /// tubes on one axis, a later extrusion joining them, of which the
    /// first alone was turned). None where nothing is found, the sketch has
    /// one region, or the set is `first`'s.
    pub(crate) fn revolved_set(
        &mut self,
        index: i64,
        sketch: i64,
        axis: &Value,
        first: Option<&RegionSet>,
        cut: bool,
        walls: &[[f64; 3]],
    ) -> Option<RegionSet> {
        if self.oracle.enabled && !self.past_states {
            return None;
        }
        let adds = self.may_remove_after(index).adds;
        if adds && (cut || walls.is_empty()) {
            return None;
        }
        let moved = self.moved_after(index);
        let info = self.sketches.get(&sketch)?.clone();
        let (a2, d2) = self.axis_line(axis, &info)?;
        let finals = stored_shapes(&mut self.oracle, self.doc.kernel(), moved)?;
        if finals.is_empty() {
            return None;
        }
        let output = self.doc.sketch_output(info.uid)?;
        let regions = &output.region_info;
        if regions.len() < 2 {
            return None;
        }
        let frame = output.frame;
        let origin = frame.point(a2);
        let axis = geom::unit(geom::sub(
            frame.point([a2[0] + d2[0], a2[1] + d2[1]]),
            origin,
        ))?;
        // A point turned by `t` about the axis (Rodrigues).
        let turn = |p: [f64; 3], t: f64| {
            let v = geom::sub(p, origin);
            let along = geom::dot(v, axis);
            let k = [
                axis[1] * v[2] - axis[2] * v[1],
                axis[2] * v[0] - axis[0] * v[2],
                axis[0] * v[1] - axis[1] * v[0],
            ];
            let (c, s) = (t.cos(), t.sin());
            [0, 1, 2].map(|i| origin[i] + v[i] * c + k[i] * s + axis[i] * along * (1.0 - c))
        };
        let inner = interior_points(regions);
        let kernel = self.doc.kernel();
        let current: Vec<&K::Shape> = if cut {
            crate::body_scope::bodies(self.doc)
                .iter()
                .map(|b| b.shape)
                .collect()
        } else {
            Vec::new()
        };
        // A cut's sketch often lies on a face: its points are turned off
        // the sketch's plane.
        let from = if cut {
            std::f64::consts::FRAC_PI_4
        } else {
            0.0
        };
        let mut made = Vec::new();
        if adds {
            // Each wall point back where the bodies lie before the later
            // moves, then in the sketch: beside the axis on either side at
            // its height and distance.
            let back = moved.as_ref().map(taken_back);
            let flat = |p: [f64; 3]| {
                let d = geom::sub(p, frame.origin);
                [geom::dot(d, frame.x_axis), geom::dot(d, frame.y_axis)]
            };
            let aside = geom::cross(geom::normal(&frame), axis);
            let at: Vec<[[f64; 2]; 2]> = walls
                .iter()
                .map(|&w| {
                    let w = back.as_ref().map_or(w, |b| b.apply_point(w));
                    let v = geom::sub(w, origin);
                    let height = geom::dot(v, axis);
                    let foot = geom::add(origin, geom::scale(axis, height));
                    let distance = geom::distance(w, foot);
                    [1.0, -1.0].map(|s| flat(geom::add(foot, geom::scale(aside, s * distance))))
                })
                .collect();
            let loops: Vec<_> = regions.iter().map(fine_loops).collect();
            let held = |p: [f64; 2]| loops.iter().position(|l| in_loops(l, p));
            for [a, b] in at {
                // (Regions on both sides of the axis: which was turned is
                // not told.)
                let i = match (held(a), held(b)) {
                    (Some(i), None) | (None, Some(i)) => i,
                    (Some(i), Some(j)) if i == j => i,
                    _ => continue,
                };
                if !made.contains(&i) {
                    made.push(i);
                }
            }
            made.sort_unstable();
            if crate::tracing() {
                eprintln!(
                    "import: the revolution's own walls lie beside {} regions ({:?})",
                    made.len(),
                    made.iter().map(|&i| regions[i].area).collect::<Vec<_>>()
                );
            }
        }
        for (i, r) in regions.iter().enumerate().filter(|_| !adds) {
            if inner[i].is_none() {
                continue;
            }
            let samples = region_samples(r, inner[i]);
            let points: Vec<[f64; 3]> = samples
                .iter()
                .flat_map(|&p| {
                    let q = frame.point(p);
                    (0..4).map(move |k| (q, from + f64::from(k) * std::f64::consts::FRAC_PI_2))
                })
                .map(|(q, t)| turn(q, t))
                .collect();
            let mut inside = vec![false; points.len()];
            for shape in &finals {
                let found = kernel.points_inside(shape, &points).ok()?;
                inside.iter_mut().zip(found).for_each(|(a, b)| *a |= b);
            }
            if cut {
                let mut had = vec![false; points.len()];
                for shape in &current {
                    let found = kernel.points_inside(shape, &points).ok()?;
                    had.iter_mut().zip(found).for_each(|(a, b)| *a |= b);
                }
                if crate::tracing() {
                    eprintln!(
                        "import:   revolved region of {:.1} mm2: {} of its {} turned points in the bodies before it, {} of them in the stored bodies",
                        r.area,
                        had.iter().filter(|b| **b).count(),
                        points.len(),
                        had.iter().zip(&inside).filter(|(h, s)| **h && **s).count()
                    );
                }
                if emptied(&had, &inside) {
                    made.push(i);
                }
                continue;
            }
            let hits = inside.chunks(4).filter(|c| c.iter().any(|b| *b)).count();
            if crate::tracing() {
                eprintln!(
                    "import:   revolved region of {:.1} mm2: {hits} of {} points in the stored bodies",
                    r.area,
                    samples.len()
                );
            }
            if hits * 4 >= samples.len().max(1) {
                made.push(i);
            }
        }
        let keys: Vec<String> = made
            .iter()
            .map(|&i| regions[i].profile.key.to_string())
            .collect();
        let same = first
            .is_some_and(|f| f.keys.len() == keys.len() && keys.iter().all(|k| f.keys.contains(k)));
        if made.is_empty() || same {
            return None;
        }
        if crate::tracing() {
            eprintln!(
                "import: the revolution's regions by the stored bodies: {}",
                made.len()
            );
        }
        Some(RegionSet {
            keys,
            guess: false,
            area: made.iter().map(|&i| regions[i].area).sum(),
            parts: made
                .iter()
                .map(|&i| (regions[i].centroid, regions[i].area))
                .collect(),
            probe: None,
            measured: false,
            exact: false,
            inferred: false,
            side: None,
            slivers: Vec::new(),
        })
    }

    /// Whether an item after `index` may empty material: anything but
    /// sketches, construction geometry, fillets, chamfers and extrusions
    /// that add material (unknown items may).
    /// Whether a pattern copies cuts and holes only (its features by their
    /// timeline indices).
    fn copies_cuts_only(&self, detail: &Option<Detail>) -> bool {
        let inputs = match detail {
            Some(Detail::CircularPattern(d)) => d.input_entities.as_ref(),
            Some(Detail::RectangularPattern(d)) => d.input_entities.as_ref(),
            _ => None,
        };
        let Some(inputs) = inputs.filter(|i| !i.is_empty()) else {
            return false;
        };
        let items = self.dump.timeline_items();
        inputs.iter().all(|r| {
            let Reference::Feature(f) = r else {
                return false;
            };
            let Some(at) = f.timeline_index.flatten() else {
                return false;
            };
            items
                .iter()
                .enumerate()
                .find(|(p, it)| it.index.unwrap_or(*p as i64) == at)
                .is_some_and(|(_, it)| match (it.object_type(), &it.detail) {
                    (Some("HoleFeature"), _) => true,
                    (_, Some(Detail::Extrude(d))) => {
                        matches!(Self::operation(d.operation.as_deref()), "cut")
                    }
                    _ => false,
                })
        })
    }

    /// A sketch's frame moved along its normal to where the extrusion being
    /// replayed starts ([`Importer::region_start`]).
    pub(crate) fn at_region_start(&self, mut frame: SketchFrame) -> SketchFrame {
        let normal = geom::normal(&frame);
        frame.origin = geom::add(frame.origin, geom::scale(normal, self.region_start));
        frame
    }

    /// How the history's moves after item `index` place the body it works on
    /// (mm): those that move it as a whole and leave no copy, as the
    /// `.sldprt` reader marks them (`_whole`, where the part stores one
    /// body). None where none does (mitcad#6526: NIST's FTC 7, moved
    /// 120.65 mm after its cuts and holes).
    pub(crate) fn moved_after(&self, index: i64) -> Option<Transform> {
        let mut moved: Option<Transform> = None;
        for (_, it) in self
            .dump
            .timeline_items()
            .iter()
            .enumerate()
            .filter(|(p, it)| it.index.unwrap_or(*p as i64) > index)
        {
            let Some(own) = whole_move(it) else {
                continue;
            };
            moved = Some(match moved {
                Some(before) => own.after(&before),
                None => own,
            });
        }
        moved
    }

    pub(crate) fn may_remove_after(&self, index: i64) -> LaterRemovals {
        let mut later = LaterRemovals::default();
        for (_, it) in self
            .dump
            .timeline_items()
            .iter()
            .enumerate()
            .filter(|(p, it)| it.index.unwrap_or(*p as i64) > index)
            .filter(|(_, it)| it.is_suppressed != Some(true))
        {
            if self.pattern_copies(it, index)
                && let Some(rotations) = self.pattern_rotations(it)
            {
                later.copies.push(rotations);
            }
            if let Some(Detail::Fillet(d)) = &it.detail {
                later.rounded.extend(
                    d.edge_sets
                        .iter()
                        .flatten()
                        .flat_map(|s| s.edges.iter().flatten())
                        .filter_map(|e| {
                            let Reference::Edge(fp) = e else {
                                return None;
                            };
                            Some((mm3(fp.start_point.flatten()?), mm3(fp.end_point.flatten()?)))
                        }),
                );
            }
            match (it.object_type(), &it.detail) {
                (
                    Some(
                        "Sketch" | "FilletFeature" | "ChamferFeature" | "ConstructionPlane"
                        | "ConstructionAxis" | "ConstructionPoint",
                    ),
                    _,
                ) => {}
                // Surfaces leave the solids as they are; a surface cut only
                // takes away, on a side not told here (mitcad#6547).
                (
                    Some("SurfaceOffsetFeature" | "SurfaceTrimFeature" | "SurfaceExtendFeature"),
                    _,
                ) => {}
                (_, Some(Detail::Extrude(d))) if d.is_solid == Some(false) => {}
                (Some("SurfaceCutFeature"), _) => {
                    later.anywhere = true;
                    later.unwalled = true;
                    later.unknown_reach = true;
                }
                (_, Some(Detail::Extrude(d))) => {
                    // The regions its file lists, where it takes them so,
                    // and their sketch.
                    let own_sketch = || {
                        profiles_of(&d.profile, &d.other)
                            .iter()
                            .find_map(|r| match r {
                                Reference::Profile(p) => p.sketch_timeline_index.flatten(),
                                _ => None,
                            })
                    };
                    let listed = || {
                        let sketch = own_sketch()?;
                        d.other.get("_profile_listed")?;
                        Some((sketch, d.other.get("_f3d_profile_loops")?.clone()))
                    };
                    if matches!(Self::operation(d.operation.as_deref()), "cut" | "intersect") {
                        // A later cut's walls tell where it reached; one
                        // without may have reached anywhere.
                        let walls: Vec<[f64; 3]> = d
                            .other
                            .get("_cut_wall_points")
                            .and_then(|v| serde_json::from_value(v.clone()).ok())
                            .unwrap_or_default();
                        // Where it takes the regions its file lists, those
                        // tell where it reached (mitcad#5499).
                        let listed = listed();
                        if walls.is_empty() {
                            later.anywhere = true;
                            later.unwalled = true;
                            match &listed {
                                Some((sketch, _)) => later.listed_unwalled.push(*sketch),
                                None => later.unknown_reach = true,
                            }
                        }
                        later.listed.extend(listed);
                        // Its reach: one side's distance (mm); None for
                        // through all, both sides or an end it goes up to.
                        let one_side = d.symmetric_extent.is_none()
                            && !d.extent_type.as_deref().is_some_and(|k| {
                                k.starts_with("Symmetric") || k.starts_with("TwoSides")
                            });
                        let reach = d
                            .extent_one
                            .as_ref()
                            .filter(|e| {
                                one_side
                                    && e.definition_type.as_deref()
                                        == Some("DistanceExtentDefinition")
                            })
                            .and_then(|e| param(&e.distance))
                            .and_then(|p| p.value)
                            .map(|v| mm(v).abs());
                        later.anywhere_before.push(later.anywhere);
                        later.cuts.push((walls, reach));
                    } else {
                        later.adds = true;
                        later.filled.extend(listed());
                        later.filled_checked.extend(
                            own_sketch().zip(d.other.get("_profile_listed_check").cloned()),
                        );
                    }
                }
                // A hole empties material only; a pattern of cuts and holes
                // too. Where the file's walls of it are read (points in the
                // space each of its cylinders emptied, mm; the part
                // reader's, mitcad#2929), they tell where it reached
                // (`hole_walls`); else it may have reached anywhere.
                (Some("HoleFeature"), _)
                | (_, Some(Detail::CircularPattern(_) | Detail::RectangularPattern(_)))
                    if it.object_type() == Some("HoleFeature")
                        || self.copies_cuts_only(&it.detail) =>
                {
                    later.anywhere = true;
                    let walls: Vec<[f64; 3]> = it
                        .detail
                        .as_ref()
                        .and_then(|d| serde_json::to_value(d).ok())
                        .and_then(|v| v.get("_cut_wall_points").cloned())
                        .and_then(|v| serde_json::from_value(v).ok())
                        .unwrap_or_default();
                    if walls.is_empty() {
                        later.unwalled = true;
                        later.unknown_reach = true;
                    } else {
                        later.hole_walls.push(walls);
                    }
                }
                // It moves the body as it is ([`Importer::moved_after`]).
                _ if whole_move(it).is_some() => {}
                _ => {
                    later.anywhere = true;
                    later.unwalled = true;
                    later.unknown_reach = true;
                    later.adds = true;
                }
            }
        }
        later
    }

    /// Puts the decoded profiles' set ([`Importer::mapped_set`]) first in
    /// `sets` (with what a probe found for the same regions); whether there
    /// is one.
    pub(crate) fn mapped_first(
        &self,
        sets: &mut Vec<RegionSet>,
        other: &serde_json::Map<String, Value>,
        sketch: i64,
    ) -> bool {
        let Some(mapped) = self.mapped_set(other, sketch) else {
            return false;
        };
        // (Without its slivers second, mitcad#4069.)
        for (i, mut mapped) in mapped.variants().into_iter().enumerate() {
            if let Some(k) = sets.iter().position(|s| same_keys(&s.keys, &mapped.keys)) {
                mapped.probe = sets.remove(k).probe;
            }
            sets.insert(i, mapped);
        }
        true
    }

    /// The regions whose material the history's next states change: a
    /// point inside each region, `depth` off the sketch plane on either
    /// side, is in a different number of bodies after than before.
    fn probed_sets(
        &mut self,
        sketch: FeatureUid,
        frame: SketchFrame,
        regions: &[Region],
        depth: Option<f64>,
        target_area: Option<f64>,
    ) -> Vec<RegionSet> {
        // Hundreds of regions (text, patterns) are not worth probing.
        if !self.oracle.enabled || regions.is_empty() || regions.len() > 300 {
            return Vec::new();
        }
        let _ = sketch;
        let inner = interior_points(regions);
        let normal = geom::normal(&frame);
        let depth = depth.unwrap_or(0.05);
        let kernel = self.doc.kernel();
        // Whether each point is inside a body: where a segment from it along
        // the sketch's normal out of the body's box crosses the body's
        // faces (mitcad#161: classifying the points took a minute on a
        // stored thread of 720 spline faces, as for thread angles,
        // mitcad#68), else the points classified.
        let inside_of = |shape: &K::Shape, points: &[[f64; 3]]| -> Option<Vec<bool>> {
            // (A box that holds the body is enough to reach out of it.)
            let crossed = kernel.enclosing_box(shape).ok().flatten().and_then(|b| {
                let reach = geom::distance(b.min, b.max) + 1.0;
                let segments: Vec<([f64; 3], [f64; 3])> = points
                    .iter()
                    .map(|&p| (p, geom::add(p, geom::scale(normal, reach))))
                    .collect();
                // All at once where the kernel can (each face set up once,
                // mitcad#181), else one by one.
                match kernel.segments_crossings(shape, &segments) {
                    Ok(all) => Some(
                        all.iter()
                            .map(|crossings| crate::ops::inside_at(crossings, 0.0))
                            .collect(),
                    ),
                    Err(_) => segments
                        .iter()
                        .map(|&(p, far)| {
                            let crossings = kernel.segment_crossings(shape, p, far).ok()?;
                            Some(crate::ops::inside_at(&crossings, 0.0))
                        })
                        .collect::<Option<Vec<bool>>>(),
                }
            });
            crossed.or_else(|| kernel.points_inside(shape, points).ok())
        };
        let count = |shapes: &[&K::Shape], points: &[[f64; 3]]| -> Option<Vec<usize>> {
            let mut counts = vec![0; points.len()];
            for shape in shapes {
                let inside = inside_of(shape, points)?;
                for (c, i) in counts.iter_mut().zip(inside) {
                    *c += usize::from(i);
                }
            }
            Some(counts)
        };
        let current: Vec<(K::Shape, Option<Sig>)> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| (b.shape.clone(), Sig::of(kernel, b.shape)))
            .collect();
        let now: f64 = current
            .iter()
            .filter_map(|(_, s)| s.map(|s| s.volume))
            .sum();
        let volume = |state: &[(StoredBody<K::Shape>, Sig)]| -> f64 {
            state.iter().map(|(_, s)| s.volume).sum()
        };
        let tolerance = refs::geometric_tolerance();
        let mut sets: Vec<RegionSet> = Vec::new();
        for q in self.lookahead(3) {
            let Ok(state) = self.oracle.state(kernel, q) else {
                continue;
            };
            // Bodies in both sets count the same before and after: only
            // the ones that differ are probed.
            let mut used = vec![false; state.len()];
            let mut before: Vec<&K::Shape> = Vec::new();
            for (shape, sig) in &current {
                let same =
                    sig.and_then(|s| (0..state.len()).find(|&j| !used[j] && state[j].1.same(&s)));
                match same {
                    Some(j) => used[j] = true,
                    None => before.push(shape),
                }
            }
            let after: Vec<&K::Shape> = state
                .iter()
                .zip(&used)
                .filter(|(_, u)| !**u)
                .map(|((b, _), _)| &b.shape)
                .collect();
            if before.is_empty() && after.is_empty() {
                continue;
            }
            for side in [1.0, -1.0] {
                let points: Vec<[f64; 3]> = inner
                    .iter()
                    .map(|p| {
                        let at = p.unwrap_or([1e9, 1e9]);
                        geom::add(frame.point(at), geom::scale(normal, side * depth))
                    })
                    .collect();
                let (Some(b), Some(a)) = (count(&before, &points), count(&after, &points)) else {
                    return sets;
                };
                if crate::tracing() {
                    for (k, r) in regions.iter().enumerate() {
                        eprintln!(
                            "import:   probe state {q} side {side}: {} area {:.3} at {:?}: {} -> {}",
                            r.profile.key, r.area, inner[k], b[k], a[k]
                        );
                    }
                }
                let chosen: Vec<&Region> = regions
                    .iter()
                    .zip(&inner)
                    .zip(b.iter().zip(&a))
                    .filter(|((_, p), (b, a))| p.is_some() && b != a)
                    .map(|((r, _), _)| r)
                    .collect();
                if chosen.is_empty() {
                    continue;
                }
                let set = RegionSet {
                    keys: chosen.iter().map(|r| r.profile.key.to_string()).collect(),
                    guess: true,
                    area: chosen.iter().map(|r| r.area).sum(),
                    parts: chosen.iter().map(|r| (r.centroid, r.area)).collect(),
                    probe: Some((side, volume(state) - now)),
                    measured: false,
                    exact: false,
                    inferred: false,
                    // A point inside a sliver narrower than the tolerance
                    // tells nothing of its material (the probe's point, a
                    // sample of its outline, can lie beside it), so the
                    // regions found come as they are and then without their
                    // slivers, as decoded ones do ([`RegionSet::variants`]):
                    // the history tells which (mitcad#5500: an extrusion
                    // whose profile left out a ring 1.8e-4 mm wide between
                    // an arc and a circle 0.00018 mm larger and a strip
                    // 9e-5 mm wide between two lines, so that its state
                    // keeps two slits 72 mm deep; with them the probed set
                    // came 2.2 mm³ over the state's change of 287300.96 mm³
                    // and 26511 mm² short of its area, the slits' walls).
                    slivers: slivers_among(&chosen, tolerance),
                    side: None,
                };
                // Some of the slivers alone too, where the area the change
                // asks for tells which (mitcad#5944).
                let kept = slivers_by_area(&chosen, &set.slivers, target_area, tolerance);
                if crate::tracing()
                    && let Some(kept) = &kept
                {
                    eprintln!(
                        "import:   probe state {q} side {side}: of its {} slivers, {kept:?} kept \
                         by the area the change asks for",
                        set.slivers.len()
                    );
                }
                for set in set.variants_keeping(kept.as_deref()) {
                    if !sets.iter().any(|s| s.keys == set.keys) {
                        sets.push(set);
                    }
                }
            }
        }
        sets
    }

    /// The item's operation. A new component's body is a new body of the
    /// component the history puts the item in: the import makes the file's
    /// components from the dump (F6, `components.rs`).
    pub fn operation(op: Option<&str>) -> &'static str {
        match op {
            Some(o) if o.starts_with("Join") => "join",
            Some(o) if o.starts_with("Cut") => "cut",
            Some(o) if o.starts_with("Intersect") => "intersect",
            _ => "new_body",
        }
    }

    /// The item's operation where the replay stands: a join made while the
    /// import has no solid body yet makes the first one (mitcad#6011). The
    /// file builds it so: a join whose tool meets no body is a new body
    /// (the `.f3d` rule, and the `.ipt` parts whose first feature, a
    /// revolution or an extrusion, is stored as a join), while MitCad's
    /// join refuses to run without a body ("there is no body to join"), so
    /// such a first feature came in as the file's stored body. With no
    /// solid at all there is nothing for the join to take in: the new body
    /// is what the file's operation does, not a guess.
    pub(crate) fn operation_here(&self, op: Option<&str>) -> &'static str {
        match Self::operation(op) {
            "join" if self.no_solid_body() => "new_body",
            operation => operation,
        }
    }

    /// Whether the import has made no solid body yet (bodies of the
    /// document from before the import are not its own, `body_scope`).
    fn no_solid_body(&self) -> bool {
        let kernel = self.doc.kernel();
        crate::body_scope::bodies(self.doc)
            .iter()
            .all(|b| kernel.solids(b.shape).map_or(true, |s| s.is_empty()))
    }

    /// The bodies a join, cut or intersection works on, to try in turn:
    /// the dump's (none: all), then, when the dump names none, those of the
    /// sketch's component that the item's history state (or the next one)
    /// changed, when that is not all of them (the stream decoder gives no
    /// participants, and a cut in the file may have left bodies in its way
    /// alone). All bodies come first, so that features keep no
    /// participants they do not need (a pattern of the feature later
    /// would combine with them).
    ///
    /// The stream decoder gives an extrusion's participants (mitcad#96):
    /// when every one is found and they are not all the solids of the
    /// sketch's component, they come first, then all bodies (unless the
    /// history's state changed only bodies they name) and the
    /// history's guess. The guess stays even where the file names every
    /// body: a join there changes only the bodies its material overlaps,
    /// while MitCad's also takes in those it only touches.
    pub fn participant_options(
        &mut self,
        index: i64,
        bodies: &Option<Vec<Reference>>,
        operation: &str,
        sketch: FeatureUid,
    ) -> Vec<Vec<String>> {
        let component = self.doc.feature(sketch).map(|f| f.component);
        self.participant_options_in(index, bodies, operation, component)
    }

    /// [`Importer::participant_options`] for the bodies of `component`.
    pub fn participant_options_in(
        &mut self,
        index: i64,
        bodies: &Option<Vec<Reference>>,
        operation: &str,
        component: Option<ComponentUid>,
    ) -> Vec<Vec<String>> {
        let decoded = self.participants(bodies);
        if !decoded.is_empty() && operation != "new_body" {
            let all = self
                .current_bodies()
                .into_iter()
                .filter(|(b, _)| self.doc.body_component(*b) == component)
                .all(|(b, _)| decoded.contains(&b.to_string()));
            let changed = self.changed_bodies(index, &[], operation, component);
            // The state changed only bodies the file names (mitcad#181): on
            // all bodies the extrusion gives those the same as on the named
            // ones, and the others must stay, so it is not tried (on bodies
            // of 14 000 faces it took 30 s a definition).
            let named_only = changed
                .as_ref()
                .is_some_and(|c| c.iter().all(|b| decoded.contains(b)));
            let mut options = Vec::new();
            if !all {
                options.push(decoded);
            }
            if !named_only || all {
                options.push(Vec::new());
            }
            if let Some(changed) = changed
                && !options.contains(&changed)
            {
                options.push(changed);
            }
            return options;
        }
        let mut options = vec![decoded.clone()];
        if let Some(changed) = self.changed_bodies(index, &decoded, operation, component) {
            // Bodies a join touches but the file does not take in (one of
            // the bodies that changed may differ from the history's only
            // by the replay's own small errors): each of them alone after.
            let alone: Vec<Vec<String>> = if changed.len() > 1 {
                changed.iter().take(4).map(|b| vec![b.clone()]).collect()
            } else {
                Vec::new()
            };
            options.push(changed);
            options.extend(alone);
        }
        options
    }

    /// See [`Importer::participant_options`].
    pub(crate) fn changed_bodies(
        &mut self,
        index: i64,
        decoded: &[String],
        operation: &str,
        component: Option<ComponentUid>,
    ) -> Option<Vec<String>> {
        if !decoded.is_empty() || operation == "new_body" || !self.oracle.enabled {
            return None;
        }
        let state = self
            .oracle
            .item_state(index)
            .unwrap_or_else(|| self.oracle.next_index());
        let kernel = self.doc.kernel();
        let after = self.oracle.state(kernel, state).ok()?;
        let after: Vec<Sig> = after.iter().map(|(_, s)| *s).collect();
        let current: Vec<(BodyUid, Sig)> = self
            .current_bodies()
            .into_iter()
            .filter(|(b, _)| self.doc.body_component(*b) == component)
            .collect();
        let unchanged_by = |same: &dyn Fn(&Sig, &Sig) -> bool| {
            let mut used = vec![false; after.len()];
            let mut changed = Vec::new();
            for (uid, sig) in &current {
                match (0..after.len()).find(|&j| !used[j] && same(&after[j], sig)) {
                    Some(j) => used[j] = true,
                    None => changed.push(uid.to_string()),
                }
            }
            changed
        };
        let mut changed = unchanged_by(&|a, b| a.same(b));
        if changed.len() == current.len() {
            // The replay can give a body other faces than the file's (its
            // faces split otherwise, mitcad#60): one the same within
            // `EXACT` apart from its faces is taken as unchanged too.
            changed = unchanged_by(&|a, b| a.distance(b) <= crate::history::EXACT);
        }
        (!changed.is_empty() && changed.len() < current.len()).then_some(changed)
    }

    /// Whether `component` lies where the item's component does: one of
    /// its occurrences placed as the item's component's first one, by the
    /// placements at the marker, so that the coordinates of the two agree
    /// (mitcad#4300).
    pub(crate) fn placed_alike(&self, component: ComponentUid) -> bool {
        if component == self.component {
            return true;
        }
        let assembly = self.doc.assembly();
        let Some(target) = assembly.paths_to(self.component).into_iter().min() else {
            return true;
        };
        let here = self.doc.path_transform(&target);
        assembly.paths_to(component).iter().any(|path| {
            let there = self.doc.path_transform(path);
            (0..3).all(|r| {
                (0..3).all(|c| (here.linear[r][c] - there.linear[r][c]).abs() <= 1e-9)
                    && (here.translation[r] - there.translation[r]).abs()
                        <= refs::geometric_tolerance()
            })
        })
    }

    /// Whether the history state of the item at `index` holds every body
    /// of the replay as it is (within [`crate::history::EXACT`], whatever
    /// its faces) and bodies more (mitcad#4300).
    pub(crate) fn state_only_adds(&mut self, index: i64) -> bool {
        let state = self
            .oracle
            .item_state(index)
            .unwrap_or_else(|| self.oracle.next_index());
        let kernel = self.doc.kernel();
        let Some(after) = self.oracle.try_sigs(kernel, state) else {
            return false;
        };
        only_adds(&self.current_sigs(), &after)
    }

    /// Whether the file's own history says that the join at `index` met no
    /// body: its state holds every body of the state before it as it was
    /// and bodies more (mitcad#6709). The two states are compared with each
    /// other, so that what the replay's earlier items are off does not count;
    /// the replay's bodies stand in for the state before where the replay is
    /// not at one.
    fn join_met_no_body(&mut self, index: i64) -> bool {
        if !self.oracle.enabled {
            return false;
        }
        let Some(state) = self.oracle.item_state(index) else {
            return false;
        };
        let kernel = self.doc.kernel();
        let before = self
            .oracle
            .cursor
            .filter(|&c| self.pending.is_empty() && c < state)
            .and_then(|c| self.oracle.try_sigs(kernel, c));
        let Some(after) = self.oracle.try_sigs(kernel, state) else {
            return false;
        };
        only_adds(&before.unwrap_or_else(|| self.current_sigs()), &after)
    }

    /// The decoded participants, once each; none unless every one is
    /// found (a part of them would leave the others out).
    pub fn participants(&self, bodies: &Option<Vec<Reference>>) -> Vec<String> {
        bodies
            .as_deref()
            .and_then(|b| self.bodies_of_refs(b))
            .unwrap_or_default()
            .into_iter()
            .map(|b: BodyUid| b.to_string())
            .collect()
    }

    /// An extent object: an origin or construction plane, a face, a body,
    /// or a point (mitcad#1329: a vertex, a sketch point or a construction
    /// point, the plane through it).
    pub(crate) fn extent_object(
        &self,
        entity: &Option<Reference>,
        def: &Definition,
    ) -> Option<Value> {
        match entity.as_ref()? {
            r @ (Reference::Vertex(_)
            | Reference::SketchEntity(_)
            | Reference::ConstructionPoint(_)) => {
                let point = self.point_options(Some(r)).into_iter().next()?;
                Some(json!({"type": "point", "point": point}))
            }
            Reference::ConstructionPlane(c) => match c.origin.clone().flatten().as_deref() {
                Some(o @ ("XY" | "XZ" | "YZ")) => {
                    Some(json!({"type": "plane", "plane": o.to_lowercase()}))
                }
                _ => {
                    let uid = c
                        .timeline_index
                        .flatten()
                        .and_then(|i| self.features.get(&i))?;
                    Some(json!({"type": "plane", "plane": uid.to_string()}))
                }
            },
            Reference::Face(fp) => {
                let (body, face) = refs::resolve_face(self.doc, fp).or_else(|| {
                    fp.point_on_face
                        .is_none()
                        .then(|| refs::resolve_cylinder_surface(self.doc, fp))
                        .flatten()
                })?;
                // The occurrence the file's reference found the face in, for
                // the extrusion's `object_links` (`links_of`), as a body
                // object's ([`Importer::body_ref`]) and a profile face's
                // have it: a face of a switch placed twice inside another
                // document (mitcad#4996) has its component on two paths.
                self.hint_path(fp, body);
                Some(
                    json!({"type": "face", "body": body.to_string(), "face": face.to_string(),
                            "chained": def.is_chained == Some(true)}),
                )
            }
            Reference::Body(fp) => {
                let body = self.body_ref(fp)?;
                Some(json!({"type": "body", "body": body.to_string(),
                            "through": def.is_minimum_solution == Some(false)}))
            }
            _ => None,
        }
    }

    /// A taper that is not zero, as a definition's value.
    fn taper_of(&self, taper: &Option<Reference>) -> Option<Value> {
        (!Self::is_zero(taper)).then(|| self.value(taper)).flatten()
    }

    /// One side's extent; Ok(None) when it is not decoded.
    fn side(
        &self,
        def: &Definition,
        taper: &Option<Reference>,
    ) -> Result<Option<(Value, Option<bool>)>, String> {
        let taper = (!Self::is_zero(taper)).then(|| self.value(taper)).flatten();
        let mut v = match def.definition_type.as_deref() {
            Some("DistanceExtentDefinition") => {
                json!({"type": "distance", "distance": self.value_or(&def.distance, "distance")?})
            }
            Some("ToEntityExtentDefinition") => {
                let object = self
                    .extent_object(&def.entity, def)
                    .ok_or("its extent's object was not found")?;
                let mut v = json!({"type": "to_object", "object": object});
                if !Self::is_zero(&def.offset) {
                    let offset = self.value_or(&def.offset, "offset")?;
                    v["offset"] = if offset_against_sweep(def) {
                        negated(offset)
                    } else {
                        offset
                    };
                }
                v
            }
            Some("ThroughAllExtentDefinition") => {
                let flip = def.is_positive_direction.map(|p| !p);
                let mut v = json!({"type": "through_all"});
                if let Some(t) = taper {
                    v["taper"] = t;
                }
                return Ok(Some((v, flip)));
            }
            // Up to the next face of the bodies the profile meets (the
            // `.sldprt` decoder, mitcad#2930): MitCad's To Next.
            Some("ToNextExtentDefinition") => {
                let flip = def.is_positive_direction.map(|p| !p);
                let mut v = json!({"type": "to_next"});
                if let Some(t) = taper {
                    v["taper"] = t;
                }
                return Ok(Some((v, flip)));
            }
            Some(other) => return Err(format!("{other} is not supported")),
            None => return Ok(None),
        };
        if let Some(t) = taper {
            v["taper"] = t;
        }
        Ok(Some((v, None)))
    }

    fn extrude(
        &mut self,
        index: i64,
        item: &TimelineItem,
        d: &ExtrudeDetail,
    ) -> Result<Vec<Candidate>, String> {
        // A surface extrusion (mitcad#455): the extrusion's walls without
        // caps, a new surface body, of the regions or of the curves.
        let surface = d.is_solid == Some(false);
        // Text profiles whose texts the file no longer has (mitcad#332): the
        // history keeps the extrusion's result, but no sketch has its
        // profile, so no region of the sketch can stand in for it. The
        // profile is read from the item's result in the history, in the
        // plane of the sketch the texts were in (mitcad#4030), as for an
        // extrusion whose sketch the file no longer has.
        if let Some(texts) = d
            .other
            .get("_f3d_missing_texts")
            .and_then(Value::as_array)
            .filter(|t| !t.is_empty())
        {
            let (sketch, sketch_index) = profiles_of(&d.profile, &d.other)
                .into_iter()
                .find_map(|p| match p {
                    Reference::Profile(p) => Some((p.sketch.flatten(), p.sketch_timeline_index)),
                    _ => None,
                })
                .unwrap_or_default();
            let plane = sketch_index
                .flatten()
                .and_then(|s| self.sketches.get(&s))
                .and_then(|info| self.doc.sketch_output(info.uid))
                .map(|output| output.frame);
            if let Some(plane) = plane {
                let read = self.history_profiles(index, item, d, Gone::Texts(plane));
                if !read.is_empty() {
                    if let Some(g) = self.guesses.as_mut() {
                        g.done = true;
                    }
                    return Ok(read);
                }
            }
            let deleted = sketch
                .map(|s| format!(" (deleted from {s})"))
                .unwrap_or_default();
            // One and several as whole messages (mitcad#1284).
            return Err(if texts.len() == 1 {
                format!("its profile is a sketch text the file no longer has{deleted}")
            } else {
                format!(
                    "its profile is {} sketch texts the file no longer has{deleted}",
                    texts.len()
                )
            });
        }
        // The faces of bodies the profile selects (mitcad#169), and the
        // profiles of its sketch.
        let (face_refs, profiles): (Vec<Reference>, Vec<Reference>) =
            profiles_of(&d.profile, &d.other)
                .into_iter()
                .partition(|p| matches!(p, Reference::Face(_)));
        let participants = d
            .participant_bodies
            .as_deref()
            .and_then(|b| self.bodies_of_refs(b))
            .unwrap_or_default();
        // No state of the file checks the item: a face that no state holds
        // either is the one its name gives (W-167).
        let unchecked = item.file_state() == mitcad_dump::ItemState::Suppressed
            || item.is_rolled_back == Some(true);
        let names_in = item.f3d.as_ref().and_then(|f| f.component);
        let by_name = |fp: &Fingerprint| {
            unchecked
                .then(|| self.whole_face_by_side_name(fp, names_in))
                .flatten()
        };
        let mut profile_faces = self.profile_faces(&face_refs, &participants, &by_name);
        // The faces are read when each is named by the file's own names
        // (the decoder found it in the history) and is the only face of
        // the replay that fits, or its name alone gives it.
        let mut faces_read = !face_refs.is_empty()
            && profile_faces.len() == face_refs.len()
            && profile_faces
                .iter()
                .zip(&face_refs)
                .all(|((body, face, _), r)| {
                    matches!(r, Reference::Face(fp)
                        if refs::face_resolved_uniquely(self.doc, fp, (*body, face))
                            || by_name(fp).is_some_and(|(b, f)| b == *body && f == *face))
                });
        // A part of an item in another component whose faces the item's
        // own operation took away: as the item's operation found them
        // (mitcad#1347).
        let mut made = None;
        if profile_faces.is_empty()
            && !face_refs.is_empty()
            && profiles.is_empty()
            && let Some((faces, read, sketch)) =
                self.part_face_sketch(index, item, &face_refs, &participants)
        {
            profile_faces = faces;
            faces_read = read;
            made = Some(sketch);
        }
        // No profile of a sketch: its faces as decoded, else perhaps a face
        // of a body (tried first), else the last sketch before it.
        let faces = if profiles.is_empty() {
            // A face no state of the file holds, which the file keeps as a
            // stored copy (mitcad#4225), first.
            let mut faces = match (&face_refs[..], profile_faces.is_empty()) {
                ([face], true) => self.stored_face_profiles(item, d, face),
                _ => Vec::new(),
            };
            faces.extend(self.face_profiles(
                index,
                item,
                d,
                &profile_faces,
                faces_read,
                made.as_ref(),
            ));
            self.with_decoded_participants(index, item, d, faces)
        } else {
            Vec::new()
        };
        // No state of the file checks an item suppressed or rolled back in
        // it: a profile of faces alone is those faces or none. The regions
        // of the last sketch before it are no input of the file's, and came
        // in as one unchecked (W-167: two suppressed extrusions of two
        // different faces both got the same region of the same sketch).
        if unchecked && profiles.is_empty() && !face_refs.is_empty() {
            if let Some(g) = self.guesses.as_mut() {
                g.done = true;
            }
            if !faces.is_empty() {
                return Ok(faces);
            }
            // Whose bodies the faces are on, for a suppressed item's retry
            // with the closed runs (as a dressup's edges, mitcad#4929).
            let own = self.component;
            let components = &self.components;
            let on: Vec<Option<ComponentUid>> = face_refs
                .iter()
                .filter_map(|r| match r {
                    Reference::Face(fp) => fp.f3d.as_ref(),
                    _ => None,
                })
                .map(|f| f.component.map_or(Some(own), |c| components.of_object(c)))
                .collect();
            self.suppressed.named_edges_on(on);
            return Err(no_face_profile(&face_refs, !profile_faces.is_empty()).to_owned());
        }
        // A profile whose records name only curves no sketch has, with no
        // sketch to take regions from (the sketch was deleted from the
        // file, mitcad#3359): read from the item's result in the history,
        // before the faces guessed by their areas.
        let deleted_sketch = profiles.is_empty()
            && face_refs.is_empty()
            && d.other
                .get("_f3d_profile_loops")
                .and_then(crate::profiles::gone_curves)
                .is_some();
        let (sketch, last_sketch) = match self.profile_sketch(&profiles, index) {
            Ok(s) => s,
            Err(e) if deleted_sketch => {
                let mut all = self.history_profiles(index, item, d, Gone::Sketch);
                if all.is_empty() && faces.is_empty() {
                    return Err(e);
                }
                all.extend(faces);
                if let Some(g) = self.guesses.as_mut() {
                    g.done = true;
                }
                return Ok(all);
            }
            Err(_) if !faces.is_empty() => {
                // Face-only profiles have no deferred sketch-region set.
                if let Some(g) = self.guesses.as_mut() {
                    g.done = true;
                }
                return Ok(faces);
            }
            Err(e) => return Err(e),
        };
        // Regions are probed halfway along a distance extent.
        let probe = d
            .extent_one
            .as_ref()
            .or(d.symmetric_extent.as_ref())
            .filter(|e| e.definition_type.as_deref() != Some("ThroughAllExtentDefinition"))
            .and_then(|e| param(&e.distance))
            .and_then(|p| p.value)
            .map(|v| mm(v).abs() / 2.0)
            .filter(|v| *v > 1e-6);
        let length = |def: &Definition| {
            param(&def.distance)
                .and_then(|p| p.value)
                .map(|v| mm(v).abs())
        };
        let kind = d.extent_type.as_deref().unwrap_or("");
        let one = d.extent_one.clone().unwrap_or_default();
        let raw = item.f3d.as_ref().and_then(|f| f.extrude.as_ref());
        // Each side's extent kind in the stream (mitcad#154): 1 a distance,
        // 2 up to an object, 4 through all.
        let raw_sides: Option<[u32; 2]> = raw
            .and_then(|r| r.sides.as_deref())
            .and_then(|s| <[u32; 2]>::try_from(s).ok());
        // The stream's extent codes: 1 one side, 2 two sides, 3 symmetric;
        // for one side 2 a distance, 1 up to an object, 0 through all.
        let raw_extent = raw.map(|r| (r.extent_a, r.extent_b));
        let symmetric = kind.starts_with("Symmetric")
            || d.symmetric_extent.is_some()
            || raw_extent.is_some_and(|(a, _)| a == Some(3));
        // The profile area the history's change asks for: the change over
        // the length swept by a distance extent (a prism's volume).
        // The faces the profile selects besides the sketch's regions
        // (mitcad#169): projected into the sketch, whose regions on them
        // the extrusion takes too. (Before the profile area the change asks
        // for, which depends on whether they are taken.)
        let face_keys = (!face_refs.is_empty() && profile_faces.len() == face_refs.len())
            .then(|| self.faces_into_sketch(index, sketch, &profile_faces))
            .flatten();
        if !face_refs.is_empty() && face_keys.is_none() && crate::tracing() {
            eprintln!(
                "import: {}: the faces its profile selects were not found or not projected",
                crate::item_name(item)
            );
        }
        let target_area = if self.oracle.enabled && d.is_thin_extrude != Some(true) {
            let swept = if symmetric {
                let s = d.symmetric_extent.as_ref().unwrap_or(&one);
                length(s).map(|l| {
                    if s.is_full_length.or(raw.and_then(|r| r.full_length)) == Some(true) {
                        l
                    } else {
                        2.0 * l
                    }
                })
            } else if kind.starts_with("TwoSides") || d.has_two_extents == Some(true) {
                let two = d.extent_two.clone().unwrap_or_default();
                length(&one).zip(length(&two)).map(|(a, b)| a + b)
            } else if one.definition_type.as_deref() == Some("DistanceExtentDefinition") {
                length(&one)
            } else {
                None
            };
            let change = match self.oracle.item_state(index) {
                Some(_) => self.history_change(index),
                None => self.change_to_next(),
            };
            // (Less the faces the profile selects besides the sketch's.)
            let faces: f64 = profile_faces.iter().map(|(_, _, a)| a).sum();
            // Faces the replay's profile cannot take (mitcad#5561): the
            // sketch's regions alone where the faces' prism cannot hold
            // the change.
            let regions_alone =
                !profiles.is_empty() && !face_refs.is_empty() && face_keys.is_none();
            let area = swept
                .zip(change)
                .and_then(|(l, c)| regions_target_area(c, l, faces, regions_alone));
            if crate::tracing() && regions_alone {
                eprintln!(
                    "import: {}: the change asks for {area:?} mm² of the sketch's regions \
                     (the selected faces' {faces:.3} mm² stay out of the profile)",
                    crate::item_name(item)
                );
            }
            area
        } else {
            None
        };
        // Checked against the history one part at a time (mitcad#181): the
        // decoded profiles' definitions first on their own, without the
        // other sets of regions (probing the next states for them took
        // 10–30 s an extrusion on large bodies, while the decoded profiles
        // gave the state for most), the others when those gave none.
        let decoded_part = match self.guesses.as_mut() {
            Some(g) if !g.named => {
                g.named = true;
                true
            }
            _ => false,
        };
        // A profile whose records name only curves its sketch no longer has
        // (mitcad#5091: the curves deleted from the sketch after the item
        // was made; the original application keeps the item's cached
        // result): no region of the sketch is its profile by the file's
        // records. Its profile read from the item's result in the history,
        // in the sketch's plane, comes after the decoded definitions and
        // before the guesses ranked by their volumes (`Candidate::first`);
        // read once, with the decoded definitions.
        let curves_gone = if (decoded_part || self.guesses.is_none())
            && face_refs.is_empty()
            && d.other
                .get("_f3d_profile_loops")
                .and_then(crate::profiles::gone_curves)
                .is_some()
        {
            let plane = self
                .sketches
                .get(&sketch)
                .and_then(|info| self.doc.sketch_output(info.uid))
                .map(|output| output.frame);
            plane
                .map(|plane| self.history_profiles(index, item, d, Gone::Curves(plane)))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        // The decoded loops of a 3D sketch's curves that leave its sketch
        // plane (mitcad#4223): their curves as a profile of curves, which
        // lies in their own plane; one alternative for each way the curves
        // cut at their joins may close, the history settling which. They
        // come before the decoded regions: those are of the sketch's
        // curves flattened into its plane, which bound other areas (the
        // lamp's panel mapped to the square under it).
        // A later pattern needs all candidates together, so no deferred
        // guesses are set up for its preceding extrusions.
        let off_plane = ((decoded_part || self.guesses.is_none())
            && face_refs.is_empty()
            && faces.is_empty()
            && !surface
            && d.is_thin_extrude != Some(true))
        .then(|| {
            d.other
                .get("_f3d_profile_loops")
                .and_then(|loops| self.off_plane_profiles(loops, sketch))
        })
        .flatten();
        let decoded_set =
            (decoded_part && off_plane.is_none() && face_refs.is_empty() && faces.is_empty())
                .then(|| {
                    crate::timed_step("the decoded loops' regions", || {
                        self.mapped_set(&d.other, sketch)
                    })
                })
                .flatten();
        if crate::tracing()
            && let Some(ways) = &off_plane
        {
            eprintln!(
                "import: {}: its profile loops leave the 3D sketch's plane: {} ways as curves",
                crate::item_name(item),
                ways.len()
            );
        }
        let decoded_only = decoded_part && (decoded_set.is_some() || off_plane.is_some());
        // A thin extrusion along sketch curves (mitcad#463): those its
        // profile names (an open path), else, when its sketch has no regions,
        // the sketch's curves that are not construction geometry, as a guess
        // the history checks.
        // A surface extrusion's curves likewise (mitcad#455).
        let wall_curves = ((d.is_thin_extrude == Some(true) || surface) && decoded_set.is_none())
            .then(|| self.wall_curves(&profiles, sketch))
            .flatten();
        // A surface extrusion along the sketch curves its profile names
        // (mitcad#4429): the curves are the file's, exactly, as a decoded
        // region set's regions are; with its other inputs read, read.
        let surface_curves_named = surface && wall_curves.as_ref().is_some_and(|(_, exact)| *exact);
        // The decoded set's slivers, by which the loop knows the set without
        // them among the definitions (mitcad#5206).
        self.sliver_profiles.remove(&index);
        let (mut sets, mapped) = if let Some(set) = decoded_set {
            if !set.slivers.is_empty() {
                self.sliver_profiles.insert(index, set.slivers.clone());
            }
            (set.variants(), true)
        } else if decoded_only {
            (Vec::new(), false)
        } else if wall_curves.is_some() {
            (vec![RegionSet::default()], false)
        } else {
            let found = crate::timed_step("region sets", || {
                self.region_sets(&profiles, sketch, probe, target_area)
            });
            let mut sets = match found {
                Ok(sets) => sets,
                // The selected loop can be the sketch's only profile,
                // leaving no regions in its support plane.
                Err(_) if off_plane.is_some() => Vec::new(),
                // No region of the sketch left at all: the profile read
                // from the history alone (mitcad#5091).
                Err(_) if !curves_gone.is_empty() => {
                    if let Some(g) = self.guesses.as_mut() {
                        g.done = true;
                    }
                    return Ok(curves_gone);
                }
                // The item names no sketch, its profile faces of bodies
                // alone, and the last sketch before it, taken as a guess,
                // has no regions (mitcad#6282: a sketch of one point between
                // the face and its extrusion): the faces' definitions, as
                // where no sketch comes before it.
                Err(_) if last_sketch && !faces.is_empty() => {
                    if let Some(g) = self.guesses.as_mut() {
                        g.done = true;
                    }
                    return Ok(faces);
                }
                Err(error) => return Err(error),
            };
            // The regions the decoded profile loops select first (mitcad#96).
            let mapped = self.mapped_first(&mut sets, &d.other, sketch);
            if mapped && let Some(first) = sets.first().filter(|s| !s.slivers.is_empty()) {
                self.sliver_profiles.insert(index, first.slivers.clone());
            }
            (sets, mapped)
        };
        if crate::tracing() {
            eprintln!(
                "import: [{:.2}] {}: {} region sets",
                crate::trace_clock(),
                crate::item_name(item),
                sets.len()
            );
        }
        let spatial_sets = off_plane.as_ref().map_or(0, Vec::len);
        // Keep the other candidates too when they were requested together.
        sets.splice(
            0..0,
            (0..spatial_sets).map(|_| RegionSet {
                exact: true,
                ..RegionSet::default()
            }),
        );
        let sketch_uid = self.sketches[&sketch].uid.to_string();
        let operation = self.operation_here(
            d.operation
                .as_deref()
                .or(raw.and_then(|r| r.operation.clone().flatten()).as_deref()),
        );
        // The decoded profiles' regions the stored bodies fill first, where
        // the decoded set is no exact selection ([`Importer::filled_set`]).
        let by_stored = d.other.get("_profile_by_stored_bodies") == Some(&json!(true));
        let join_too = d.other.get("_profile_join_by_stored_bodies") == Some(&json!(true));
        // A later use of a shared sketch (the `.sldprt` import's,
        // mitcad#2930): among all the sketch's regions, whatever the loop
        // selects, exactly or not.
        let all = d.other.get("_profile_among_all") == Some(&json!(true));
        // A cut's own walls on the stored bodies (mm).
        let walls: Vec<[f64; 3]> = d
            .other
            .get("_cut_wall_points")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        self.region_moved = self.moved_after(index);
        // The direction it runs along where the file names one that is not
        // square to its sketch (the `.sldprt` reader's, mitcad#6526).
        let direction: Option<[f64; 3]> = d
            .other
            .get("_direction")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .and_then(geom::unit);
        self.region_along = direction;
        // Where it starts, off its sketch by a decoded offset.
        self.region_start = d
            .start_extent
            .as_ref()
            .filter(|s| s.definition_type.as_deref() == Some("OffsetStartDefinition"))
            .and_then(|s| param(&s.offset))
            .and_then(|p| p.value)
            .map_or(0.0, mm);
        // A cut's reach off its start: one side's distance; up to a planar
        // face parallel to the sketch (no offset), how far that face lies
        // from the sketch's plane (mitcad#2930: a bar's slot cut up to an
        // earlier rebate's floor, whose regions the material test saw kept
        // at the default depths below the floor, so every region its walls
        // lie near was cut).
        let reach = (!symmetric
            && one.definition_type.as_deref() == Some("DistanceExtentDefinition"))
        .then(|| length(&one))
        .flatten()
        .or_else(|| {
            if symmetric
                || one.definition_type.as_deref() != Some("ToEntityExtentDefinition")
                || !Self::is_zero(&one.offset)
            {
                return None;
            }
            let Some(Reference::Face(fp)) = one.entity.as_ref() else {
                return None;
            };
            let normal = fp
                .geometry
                .as_ref()
                .filter(|g| g.geometry_type.as_deref() == Some("Plane"))
                .and_then(|g| g.normal)?;
            let frame =
                self.at_region_start(self.doc.sketch_output(self.sketches[&sketch].uid)?.frame);
            let n = geom::normal(&frame);
            if geom::dot(geom::unit(normal)?, n).abs() < 1.0 - 1e-6 {
                return None;
            }
            let s = geom::dot(geom::sub(geom::mm3(fp.point_on_face?), frame.origin), n).abs();
            (s > 1e-6).then_some(s)
        });
        // A cut whose loop selects no region (an arc that the edges of the
        // face it lies on close: mitcad#2930, a bar tip's rounded end) is
        // chosen among all the regions just the same, none of them the
        // loop's (the replay's own first choice is no loop of the file).
        let cut_unmapped = !mapped && operation == "cut";
        // The regions the file lists (the `.sldprt` import's
        // `_profile_listed_check`: a first use's regions or contours, a
        // later use's contours, regions read by a point inside each or by
        // their boxes; mitcad#5499): the file's own choice where the stored
        // bodies agree with them, before the choice by the stored bodies;
        // otherwise that choice, as before.
        let listed = d
            .other
            .get("_profile_listed_check")
            .filter(|_| by_stored)
            .map(|listed| {
                let later = self.may_remove_after(index);
                let set = crate::timed_step("the regions the file lists", || {
                    self.listed_set(listed, sketch, operation, reach, &walls, &later, false)
                });
                // Its last list where it names other regions (the list as an
                // edit of the feature left it), where the stored bodies
                // agree with that and not with the first (mitcad#6526).
                if let (Err(why), Some(last)) = (&set, d.other.get("_profile_listed_last")) {
                    let other = crate::timed_step("the regions the file lists", || {
                        self.listed_set(last, sketch, operation, reach, &walls, &later, false)
                    });
                    if crate::tracing() {
                        eprintln!(
                            "import: {}: the first regions the file lists are not taken ({why}), its last list {}",
                            crate::item_name(item),
                            if other.is_ok() { "is" } else { "neither" }
                        );
                    }
                    return other.or(set);
                }
                // Its last list, which holds those regions and more, where
                // the stored bodies agree with that too (they do with the
                // first where a later item may have emptied the rest;
                // mitcad#2930).
                let Some(fuller) = d
                    .other
                    .get("_profile_listed_fuller")
                    .filter(|_| set.is_ok())
                else {
                    return set;
                };
                let both_sides = self.cut_both_sides;
                let more = crate::timed_step("the regions the file lists", || {
                    self.listed_set(fuller, sketch, operation, reach, &walls, &later, false)
                });
                if more.is_err() {
                    self.cut_both_sides = both_sides;
                }
                more.or(set)
            });
        // A later use whose listed regions are taken as they are
        // (`_profile_listed`, mitcad#5199) and whose chooser lists contours
        // besides them (`_profile_listed_contours`, mitcad#5769): the
        // regions those contours bound are checked against the stored
        // bodies alone, and added to its regions where they agree, as the
        // file's own choice (the sign's letters cut); where they do not
        // (the sign's band and logo cuts, whose contours bound regions the
        // stored bodies keep full), its regions are taken alone, as before,
        // and only the trace says why.
        let as_listed = (listed.is_none()
            && mapped
            && d.other.get("_profile_listed") == Some(&json!("regions")))
        .then(|| d.other.get("_f3d_profile_loops"))
        .flatten();
        let besides: Option<(RegionSet, Value)> = as_listed
            .zip(d.other.get("_profile_listed_contours"))
            .and_then(|(loops, contours)| {
                let mut value = loops.as_array().cloned().unwrap_or_default();
                value.extend(contours.as_array().cloned().unwrap_or_default());
                let value = Value::Array(value);
                let check = json!({"kind": "regions_and_contours", "value": value, "as_is": loops});
                let later = self.may_remove_after(index);
                let set = crate::timed_step("the contours the file lists", || {
                    self.listed_set(&check, sketch, operation, reach, &walls, &later, false)
                });
                match set {
                    Ok(set) => Some((set, value)),
                    Err(why) => {
                        if crate::tracing() {
                            eprintln!(
                                "import: [{:.2}] {}: the regions the contours the file lists bound are not added to the regions it lists: {why}",
                                crate::trace_clock(),
                                crate::item_name(item)
                            );
                        }
                        None
                    }
                }
            });
        // A later use's cut whose listed regions are taken as they are
        // (`_profile_listed`, mitcad#5199), with the regions its contours
        // bound where they were added (above), after which nothing empties
        // or adds material: the same check, with the regions the stored
        // bodies show it emptied besides them; set first only where it adds
        // some (mitcad#5499).
        let rest = as_listed
            .filter(|_| operation == "cut")
            .map(|loops| besides.as_ref().map_or(loops, |(_, value)| value))
            .and_then(|loops| {
            let later = self.may_remove_after(index);
            if !later.none() || later.adds || later.unknown_reach {
                return None;
            }
            let listed = json!({"kind": "regions", "value": loops});
            let set = crate::timed_step("the regions the file lists", || {
                self.listed_set(&listed, sketch, operation, reach, &walls, &later, true)
            });
            match set {
                Ok(set) if !set.exact => Some(set),
                Ok(_) => None,
                Err(why) => {
                    if crate::tracing() {
                        eprintln!(
                            "import: [{:.2}] {}: the stored bodies show no more regions it emptied: {why}",
                            crate::trace_clock(),
                            crate::item_name(item)
                        );
                    }
                    None
                }
            }
        });
        let rest_taken = rest.is_some();
        let listed = listed.or(rest.map(Ok)).or(besides.map(|(set, _)| Ok(set)));
        if crate::tracing()
            && let Some(Err(why)) = &listed
        {
            eprintln!(
                "import: [{:.2}] {}: the regions the file lists are not taken: {why}",
                crate::trace_clock(),
                crate::item_name(item)
            );
        }
        let listed_keys: Option<Vec<String>> = listed
            .as_ref()
            .and_then(|l| l.as_ref().ok())
            .map(|s| s.keys.clone());
        // Why the regions the file lists are not taken, for the item's note
        // (mitcad#5733: a corpus import's report names the cause, which
        // region or box disagrees and by how much, without a trace).
        let listed_why: Option<String> = listed.as_ref().and_then(|l| l.as_ref().err()).cloned();
        let sets = match listed {
            Some(Ok(set)) => {
                let mut sets = sets;
                sets.insert(0, set);
                sets
            }
            _ => match sets
                .first()
                .filter(|_| (mapped || cut_unmapped) && by_stored)
                .map(|s| {
                    if mapped {
                        s.clone()
                    } else {
                        RegionSet::default()
                    }
                }) {
                Some(first) => {
                    let later = self.may_remove_after(index);
                    let filled = crate::timed_step("regions by the stored bodies", || {
                        self.filled_set(
                            &first, sketch, operation, reach, join_too, all, &walls, &later,
                        )
                    });
                    match filled {
                        Some(filled) => {
                            let mut sets = sets;
                            sets.insert(0, filled);
                            sets
                        }
                        None => sets,
                    }
                }
                None => sets,
            },
        };
        let sketch_uid_of = self.sketches[&sketch].uid;
        let participant_options = crate::timed_step("participant options", || {
            self.participant_options(index, &d.participant_bodies, operation, sketch_uid_of)
        });
        if crate::tracing() {
            eprintln!(
                "import: [{:.2}] {}: {} participant options",
                crate::trace_clock(),
                crate::item_name(item),
                participant_options.len()
            );
        }
        let decoded_flip = self.decoded_flip(raw, self.sketches[&sketch].uid);
        // A join whose tool touches no body makes a new body (the .f3d rule):
        // when the history's state has more bodies, that too.
        let join_as_new = operation == "join" && self.oracle.enabled && {
            let state = self
                .oracle
                .item_state(index)
                .unwrap_or_else(|| self.oracle.next_index());
            let kernel = self.doc.kernel();
            let after = self.oracle.try_sigs(kernel, state).map_or(0, |s| s.len());
            after > self.current_sigs().len()
        };
        // A cut whose history state keeps every body as it was and has
        // bodies more (mitcad#4300): the file kept its tool as new bodies.
        let cut_as_new = operation == "cut" && self.oracle.enabled && self.state_only_adds(index);
        // A join of one body whose tool may lie wholly outside it, against
        // it along an edge only (mitcad#6282): the body the file joins it
        // to, and the volume the item's state adds.
        let joined_apart = (operation == "join" && !join_as_new && !surface && self.oracle.enabled)
            .then(|| self.participants(&d.participant_bodies))
            .and_then(|bodies| match <[String; 1]>::try_from(bodies) {
                Ok([target]) => Some((target, self.history_change(index)?)),
                Err(_) => None,
            });

        // Extents: (extent, flip, guess, length swept in mm when known).
        let mut extents: Vec<ExtentChoice> = Vec::new();
        if surface && d.other.get("_ipt_spans_part") == Some(&json!(true)) {
            let (extent, flip) = self
                .part_span(self.sketches[&sketch].uid)
                .ok_or("the part has no flat ends across the surface's direction")?;
            extents.push((extent, flip, false, None));
        } else if symmetric
            && d.symmetric_extent
                .as_ref()
                .unwrap_or(&one)
                .distance
                .is_none()
        {
            // Symmetric through all (no distance).
            extents.push((
                json!({"type": "through_all", "both_sides": true}),
                false,
                false,
                None,
            ));
        } else if symmetric {
            let s = d.symmetric_extent.as_ref().unwrap_or(&one);
            // Without the stream decoder's length: a half each way first.
            let fulls = match (s.is_full_length, raw.and_then(|r| r.full_length)) {
                // An API dump says it.
                (Some(full), None) => vec![(full, false)],
                // The stream decoder's (mitcad#96) first, the other after it.
                (Some(full), Some(_)) | (None, Some(full)) => {
                    vec![(full, false), (!full, true)]
                }
                (None, None) => vec![(false, false), (true, true)],
            };
            for (full, guess) in fulls {
                let mut v = json!({"type": "symmetric", "distance": self.value_or(&s.distance, "distance")?,
                                   "full_length": full});
                let taper = s.taper_angle.clone().or(d.taper_angle_one.clone());
                if !Self::is_zero(&taper) {
                    v["taper"] = self.value_or(&taper, "taper")?;
                }
                let swept = length(s).map(|l| if full { l } else { 2.0 * l });
                extents.push((v, false, guess, swept));
            }
        } else if kind.starts_with("TwoSides") || d.has_two_extents == Some(true) {
            let two = d.extent_two.clone().unwrap_or_default();
            // A side without a distance or an object in the stream is
            // through all (its code there is 4).
            let through_all = |def: &Definition, taper: &Option<Reference>| {
                let mut v = json!({"type": "through_all"});
                if !Self::is_zero(taper)
                    && let Some(t) = self.value(taper)
                {
                    v["taper"] = t;
                }
                (raw.is_some() && def.definition_type.is_none()).then_some((v, None))
            };
            // A side up to a face the replay does not have as it is goes
            // up to its plane (mitcad#104).
            let side = |def: &Definition, taper: &Option<Reference>| {
                if def.definition_type.as_deref() == Some("ToEntityExtentDefinition")
                    && self.extent_object(&def.entity, def).is_none()
                    && let Some(mut v) = self.decoded_plane(def)?
                {
                    if !Self::is_zero(taper)
                        && let Some(t) = self.value(taper)
                    {
                        v["taper"] = t;
                    }
                    return Ok(Some((v, None)));
                }
                self.side(def, taper)
            };
            let (s1, side_one_flip) = match side(&one, &d.taper_angle_one)? {
                Some(s) => s,
                None => through_all(&one, &d.taper_angle_one).ok_or("side one not decoded")?,
            };
            let (s2, _) = match side(&two, &d.taper_angle_two)? {
                Some(s) => s,
                None => through_all(&two, &d.taper_angle_two).ok_or("side two not decoded")?,
            };
            let swept = length(&one).zip(length(&two)).map(|(a, b)| a + b);
            // Side one goes along the decoded direction; up to an object,
            // towards the side of the sketch the object lies on.
            // Two distances go along the sketch's normal, each by its
            // parameter's sign; the stored vector tells no side there
            // (mitcad#186).
            let flip = if s1["type"] == "to_object" {
                self.to_object_flip(&one, raw, sketch, index)
                    .or(decoded_flip)
            } else if s1["type"] == "distance" && s2["type"] == "distance" {
                Some(false)
            } else if s1["type"] == "through_all" {
                // Side one through all goes the way its flag says (as a
                // one-sided extent does); side two the other way.
                side_one_flip.or(decoded_flip)
            } else {
                decoded_flip
            }
            .unwrap_or(false);
            let v = json!({"type": "two_sides", "side1": s1, "side2": s2});
            extents.push((v.clone(), flip, false, swept));
            extents.push((v, !flip, true, swept));
        } else if one.definition_type.as_deref() == Some("ToEntityExtentDefinition")
            && self.extent_object(&one.entity, &one).is_none()
        {
            // Up to a planar face the decoder named but the replay does not
            // have as it is (mitcad#96): its plane first.
            let plane = self.decoded_plane(&one)?;
            if crate::tracing() {
                eprintln!(
                    "import: [{:.2}] {} (item {index}): its extent's face is not in the replay \
                     as it is; as the decoder found it: {:?}",
                    crate::trace_clock(),
                    crate::item_name(item),
                    ExtentFaceSeen::of(&one)
                );
                // The faces nearest to its point, of the bodies of the
                // component the decoder found it in where it names one
                // (mitcad#5112).
                if let Some(Reference::Face(fp)) = one.entity.as_ref() {
                    let component = fp
                        .f3d
                        .as_ref()
                        .and_then(|f| f.component)
                        .map(|c| self.components.of_object(c));
                    let keep = |b: BodyUid| {
                        component.is_none_or(|c| c.is_some() && self.doc.body_component(b) == c)
                    };
                    // (face, body, surface type, mm off)
                    let near: Vec<(String, String, String, f64)> =
                        refs::nearest_faces(self.doc, fp, &keep, 5)
                            .into_iter()
                            .map(|(body, face, surface, d)| {
                                (face.to_string(), body.to_string(), surface, d)
                            })
                            .collect();
                    eprintln!(
                        "import: [{:.2}] {} (item {index}): the faces nearest to its point: {near:?}",
                        crate::trace_clock(),
                        crate::item_name(item),
                    );
                }
            }
            if let Some(v) = &plane {
                let flip = self
                    .to_object_flip(&one, raw, sketch, index)
                    .or(decoded_flip)
                    .unwrap_or(false);
                extents.push((v.clone(), flip, false, None));
                extents.push((v.clone(), !flip, true, None));
            }
            // Up to an object the decoder does not name: planar faces
            // parallel to the sketch, nearest first, and through all.
            if !self.oracle.enabled {
                if plane.is_none() {
                    return Err("its extent's object was not decoded".to_owned());
                }
            } else {
                extents.extend(self.to_object_guesses(sketch, index, &one, None)?);
            }
            // With the extrusion's taper (an `.ipt` extrusion up to a face
            // keeps one).
            if let Some(t) = self.taper_of(&d.taper_angle_one) {
                for e in &mut extents {
                    e.0["taper"] = t.clone();
                }
            }
        } else {
            match self.side(&one, &d.taper_angle_one)? {
                Some((mut v, flip)) => {
                    // Up to a body apart from the sketch's plane: its first
                    // face, whatever the solution byte (mitcad#5183); the
                    // far side stays a guess below ("the other solution").
                    if self.first_face_of_body_apart(&mut v, &one, sketch, index)
                        && crate::tracing()
                    {
                        eprintln!(
                            "import: [{:.2}] {}: up to a body apart from the sketch's plane: \
                             its first face (the file's far-side byte left as a guess)",
                            crate::trace_clock(),
                            crate::item_name(item)
                        );
                    }
                    let flip = if v["type"] == "to_object" {
                        flip.or(self.to_object_flip(&one, raw, sketch, index))
                    } else {
                        flip
                    };
                    // A one-sided distance goes along the sketch's normal by
                    // its parameter's sign: the reference models store the
                    // same vector for a negative direction, a negative
                    // distance and a positive one, and of the corpus'
                    // settled extrusions with a stored vector against the
                    // normal 8 of 9 went along it (mitcad#186).
                    // A side through all goes the way its flag byte says
                    // (0 along the normal, 1 against it; the API reference
                    // dumps agree on all 78 through-all extents), whatever
                    // the history would accept; without the byte the
                    // stored vector's side is a guess.
                    let through_all = v["type"] == "through_all";
                    let through_all_read = through_all && flip.is_some();
                    let flip = if v["type"] == "distance" && raw_sides == Some([1, 0]) {
                        false
                    } else {
                        flip.or(decoded_flip).unwrap_or(false)
                    };
                    let swept = length(&one);
                    // A cut whose regions the stored bodies show emptied
                    // alike on both sides of its sketch (`filled_set`): its
                    // distance both ways first (mitcad#2930: tool holders'
                    // cuts across a turned body, one distance stored).
                    if v["type"] == "distance" && operation == "cut" && self.cut_both_sides {
                        let both =
                            json!({"type": "two_sides", "side1": v.clone(), "side2": v.clone()});
                        extents.push((both, false, false, swept.map(|l| 2.0 * l)));
                    }
                    extents.push((v.clone(), flip, through_all && !through_all_read, swept));
                    if decoded_flip.is_some() || flip || through_all {
                        extents.push((v.clone(), !flip, true, swept));
                    }
                    // An offset up to an object on the other side of it (the
                    // sign taken from the face's normal, mitcad#3765), as a
                    // guess the history checks.
                    if v["type"] == "to_object" && !v["offset"].is_null() {
                        let mut other = v.clone();
                        other["offset"] = negated(v["offset"].clone());
                        extents.push((other, flip, true, swept));
                    }
                    if through_all {
                        let mut both = v.clone();
                        both["both_sides"] = json!(true);
                        extents.push((both, false, true, None));
                    }
                    // The decoder cannot tell a symmetric extent (code 3).
                    if d.extent_type.is_none() && v["type"] == "distance" {
                        let mut s = v.clone();
                        s["type"] = json!("symmetric");
                        extents.push((s, false, true, swept.map(|l| 2.0 * l)));
                    }
                    // The object the decoder named (mitcad#96) first, then
                    // a planar face's whole plane (a face of the replay
                    // bounded otherwise, or another piece of the plane),
                    // then the faces the history may settle.
                    if v["type"] == "to_object" && self.oracle.enabled {
                        let from = extents.len();
                        // Up to a body, the other solution too (its first
                        // face or its far side): an extrusion that fills a
                        // pocket of its participant up to the face of the body
                        // above it stores the far side's flag.
                        if v["object"]["type"] == "body" {
                            let mut other = v.clone();
                            other["object"]["through"] = json!(v["object"]["through"] != true);
                            extents.push((other.clone(), flip, true, None));
                            extents.push((other, !flip, true, None));
                        }
                        if let Ok(Some(p)) = self.decoded_plane(&one) {
                            extents.push((p.clone(), flip, true, None));
                            extents.push((p, !flip, true, None));
                        }
                        if let Ok(guesses) =
                            self.to_object_guesses(sketch, index, &one, Some(&v["object"]))
                        {
                            extents.extend(guesses);
                        }
                        if let Some(t) = self.taper_of(&d.taper_angle_one) {
                            for e in &mut extents[from..] {
                                e.0["taper"] = t.clone();
                            }
                        }
                    }
                }
                None => {
                    // Not a distance (the decoder leaves the extent out):
                    // through all is the likeliest, and certain with the
                    // stream's extent code for it, or a one-sided input
                    // slot through all of bodies (mitcad#96), and a decoded
                    // direction.
                    let slot = raw.is_some_and(|r| {
                        r.extent_a == Some(1) && r.slot_roles.iter().flatten().any(|&x| x == 5)
                    });
                    let through_all = raw_extent == Some((Some(1), Some(0))) || slot;
                    let flip = decoded_flip.unwrap_or(false);
                    for (flip, guess) in [
                        (flip, !(through_all && decoded_flip.is_some())),
                        (!flip, true),
                    ] {
                        extents.push((json!({"type": "through_all"}), flip, guess, None));
                    }
                    extents.push((
                        json!({"type": "through_all", "both_sides": true}),
                        false,
                        true,
                        None,
                    ));
                }
            }
        }
        let sign = match operation {
            "cut" => Some(-1.0),
            "intersect" => None,
            _ => Some(1.0),
        };
        let start = self.extrude_start(d)?;
        let thin = if d.is_thin_extrude == Some(true) {
            // The file's side one lies inside the profile (towards its
            // material), side two outside it (the reference models' thin
            // variants, mitcad#186); the model's side one is the one away
            // from the material, so the sides swap.
            let location = |l: &Option<String>| match l.as_deref() {
                Some(l) if l.contains("Center") => "center",
                Some(l) if l.contains("Both") => "both",
                Some(l) if l.contains("Side2") => "side1",
                _ => "side2",
            };
            let mut t = json!({"location": location(&d.thin_extrude_wall_location_one),
                               "thickness": self.value_or(&d.thin_extrude_wall_thickness_one, "wall thickness")?});
            // Walls on both sides of the profile (the `.sldprt` import's,
            // mitcad#2930): the first thickness outside it, this one inside.
            if t["location"] == "both" {
                let inside: Option<Reference> = d
                    .other
                    .get("_thinExtrudeWallThicknessInside")
                    .and_then(|v| serde_json::from_value(v.clone()).ok());
                t["thickness2"] = self.value_or(&inside, "inside wall thickness")?;
            }
            if d.thin_extrude_wall_thickness_two.is_some() {
                t["side2"] = json!({"location": location(&d.thin_extrude_wall_location_two),
                    "thickness": self.value_or(&d.thin_extrude_wall_thickness_two, "wall thickness")?});
            }
            Some(t)
        } else {
            None
        };
        // The side of the sketch plane a one-sided extent goes to (±1 along
        // its normal); None for both sides.
        let distance_sign = param(&one.distance)
            .and_then(|p| p.value)
            .map_or(1.0, |v| if v < 0.0 { -1.0 } else { 1.0 });
        let side_of = |extent: &Value, flip: bool| -> Option<f64> {
            let along = if flip { -1.0 } else { 1.0 };
            match extent["type"].as_str() {
                Some("distance") => Some(along * distance_sign),
                Some("to_object") => Some(along),
                Some("through_all") if extent["both_sides"] != true => Some(along),
                _ => None,
            }
        };
        // What the stream's bytes give (mitcad#186): a candidate is `read`
        // when its profile selection is exact, and its operation, start,
        // thin-wall block, bodies and extent are each read from the stream
        // (an extent by its codes and parameters, a direction only where a
        // byte decides it).
        let full_length_read = d
            .symmetric_extent
            .as_ref()
            .unwrap_or(&one)
            .is_full_length
            .or(raw.and_then(|r| r.full_length))
            .is_some();
        // A side up to an object: side one by its code; side two where the
        // stream keeps the block of its object (the nearest-solution byte),
        // for the stream's side codes name the first side only after an
        // object.
        let second_object_read = d
            .extent_two
            .as_ref()
            .is_some_and(|e| e.is_minimum_solution.is_some());
        let side_read = |side: &Value, code: u32, second: bool| match side["type"].as_str() {
            Some("distance") => code == 1,
            Some("through_all") => code == 4,
            Some("to_object") if second => code == 2 || (code == 0 && second_object_read),
            Some("to_object") => code == 2,
            _ => false,
        };
        let extent_read = |extent: &Value, flip: bool| -> bool {
            match (extent["type"].as_str(), raw_sides) {
                (Some("distance"), Some([1, 0])) => !flip,
                (Some("symmetric"), Some([1, 0] | [1, 1])) => full_length_read,
                (Some("through_all"), Some([4, 4])) => extent["both_sides"] == true && !flip,
                // One side through all: the flag byte decides the side, 0
                // along the sketch's normal, 1 against it, in every writer.
                (Some("through_all"), Some([4, 0])) => {
                    extent["both_sides"] != true
                        && raw
                            .and_then(|r| r.flag)
                            .filter(|f| *f <= 1)
                            .is_some_and(|f| flip == (f == 1))
                }
                (Some("two_sides"), Some([a, b])) => {
                    // Two distances go along the sketch's normal; a side up
                    // to an object towards the object's side.
                    let direction = if extent["side1"]["type"] == "to_object" {
                        self.to_object_flip(&one, raw, sketch, index) == Some(flip)
                    } else if extent["side1"]["type"] == "through_all" {
                        // Side one through all: the flag byte decides the
                        // direction, as for one side.
                        raw.and_then(|r| r.flag)
                            .filter(|f| *f <= 1)
                            .is_some_and(|f| flip == (f == 1))
                    } else {
                        !flip
                    };
                    direction
                        && side_read(&extent["side1"], a, false)
                        && side_read(&extent["side2"], b, true)
                }
                // Up to an object: the object the stream names, on the side
                // of the sketch's plane it lies on (or the flag byte).
                (Some("to_object"), Some([2, 0])) => {
                    self.to_object_flip(&one, raw, sketch, index) == Some(flip)
                }
                _ => false,
            }
        };
        let start_read = match (raw.and_then(|r| r.start), &start) {
            (Some(0), None) => true,
            (Some(1), Some(s)) => s["type"] == "offset",
            (Some(2), Some(s)) => s["type"] == "object",
            _ => false,
        };
        let thin_read = match raw.and_then(|r| r.thin) {
            Some(false) => d.is_thin_extrude != Some(true),
            // A two-sided thin extrusion's second wall (mitcad#25).
            Some(true) => {
                thin.is_some()
                    && (raw_sides.is_some_and(|s| s[1] == 0)
                        || (d.thin_extrude_wall_location_two.is_some()
                            && d.thin_extrude_wall_thickness_two.is_some()))
            }
            None => false,
        };
        // (The sketch's regions on the faces make up the faces' area, which
        // `face_keys` holds.)
        let read_inputs = ((face_refs.is_empty() && face_keys.is_none())
            || (faces_read && face_keys.is_some()))
            && !last_sketch
            && raw.is_some_and(|r| matches!(r.operation_code, Some(1..=4)))
            && start_read
            && thin_read
            && (operation == "new_body" || !self.participants(&d.participant_bodies).is_empty());
        if crate::tracing() {
            eprintln!(
                "import: [{:.2}] {} (item {}): extrude read: faces={} faces_read={faces_read} face_keys={} last_sketch={} op_code={:?} start_read={} thin_read={} participants={} raw_sides={:?} extents_read={:?} mapped={} sets={:?}",
                crate::trace_clock(),
                crate::item_name(item),
                index,
                face_refs.is_empty(),
                face_keys.is_none(),
                !last_sketch,
                raw.and_then(|r| r.operation_code),
                start_read,
                thin_read,
                operation == "new_body" || !self.participants(&d.participant_bodies).is_empty(),
                raw_sides,
                extents
                    .iter()
                    .map(|(e, f, _, _)| extent_read(e, *f))
                    .collect::<Vec<_>>(),
                mapped,
                sets.iter().map(|s| (s.exact, s.guess)).collect::<Vec<_>>()
            );
        }
        let sketch_component = self
            .doc
            .feature(self.sketches[&sketch].uid)
            .map(|f| f.component);
        // Profiles the file takes from several sketches (mitcad#3770): the
        // sketches' curves as one profile of curves.
        let curve_profile = (mapped && wall_curves.is_none() && !surface)
            .then(|| self.profile_curve_entries(&d.other, sketch))
            .flatten();
        let mut candidates = Vec::new();
        // Profile sets outside, extents inside: the likeliest extent of
        // each set is tried before the next set.
        for (k, set) in sets.iter().enumerate() {
            // (The decoded set without its slivers second, mitcad#4069.)
            // (Each way of a profile of curves off the plane too.)
            let spatial = k < spatial_sets;
            let decoded = spatial
                || mapped
                    && (k == spatial_sets
                        || k == spatial_sets + 1 && !sets[spatial_sets].slivers.is_empty());
            for (extent, flip, extent_guess, swept) in &extents {
                // A set whose side the stored bodies show goes that way: an
                // extent the other way is turned round (mitcad#2930: a
                // bar's cut whose end condition is reversed, tried the other
                // way, cut nothing, and the next set took the wrong pockets).
                let turned;
                let flip = match set.side.zip(side_of(extent, *flip)) {
                    Some((want, goes)) if want != goes => {
                        turned = !*flip;
                        &turned
                    }
                    _ => flip,
                };
                let profiles: Vec<Value> = set
                    .keys
                    .iter()
                    .map(|r| json!({"sketch": sketch_uid, "region": r}))
                    .collect();
                let mut def = json!({"type": "extrude", "profiles": profiles, "extent": extent,
                                     "flip": flip, "operation": operation});
                // The loops off the 3D sketch's plane (mitcad#4223).
                if let Some(entries) = off_plane.as_ref().and_then(|ways| ways.get(k)) {
                    if let Some(o) = def.as_object_mut() {
                        o.remove("profiles");
                    }
                    def["profile_curves"] = json!(entries);
                }
                if let Some(s) = &start {
                    def["start"] = s.clone();
                }
                if let Some(v) = direction {
                    def["direction"] = json!(v);
                }
                if let Some(t) = &thin {
                    def["thin"] = t.clone();
                }
                if let Some((curves, _)) = &wall_curves {
                    def.as_object_mut().map(|o| o.remove("profiles"));
                    let curves = json!({"sketch": sketch_uid, "curves": curves});
                    if surface {
                        def["curves"] = curves;
                    } else {
                        def["thin"]["curves"] = curves;
                    }
                }
                if surface {
                    def["surface"] = json!(true);
                }
                // Objects on other components' bodies (mitcad#104): the
                // extrusion goes where its sketch is and links them.
                if let Some(own) = sketch_component {
                    let links = self.object_links(own, &def)?;
                    if !links.is_empty() {
                        def["object_links"] = Value::Object(links);
                    }
                }
                let mut c = Candidate::new(def);
                // Without tapers, a prism's volume (overlaps aside); regions
                // a history state changes on the extrusion's side, the
                // state's change (a cut deeper than the body removes less
                // than its prism), so that they are tried first.
                c.predicted = match set.probe {
                    Some((side, change)) if side_of(extent, *flip).is_none_or(|s| s == side) => {
                        Some(change)
                    }
                    _ => sign.zip(*swept).map(|(s, l)| s * l * set.area),
                };
                let mut notes = Vec::new();
                if last_sketch {
                    notes.push("the sketch is the last one before it".to_owned());
                }
                if set.guess || *extent_guess {
                    c.guess = true;
                }
                if last_sketch || set.guess || set.inferred || *extent_guess {
                    c.input_provenance = InputProvenance::Inferred;
                } else if read_inputs
                    && extent_read(extent, *flip)
                    && ((decoded && set.exact) || surface_curves_named)
                {
                    c.input_provenance = InputProvenance::Read;
                }
                c.first = (decoded && !*extent_guess) || set.measured;
                // A surface changes no volume (mitcad#455).
                if surface || spatial {
                    c.predicted = None;
                }
                if let Some((_, exact)) = &wall_curves {
                    c.predicted = None;
                    if !exact {
                        c.guess = true;
                        c.input_provenance = InputProvenance::Inferred;
                        notes.push("the walls follow the sketch's curves".to_owned());
                    }
                }
                if decoded && crate::tracing() && c.input_provenance == InputProvenance::Unknown {
                    eprintln!(
                        "import: extrusion not read: faces {} keys {} last sketch {last_sketch} \
                         operation {:?} start {start_read} thin {thin_read} participants {} \
                         exact {} extent {} sides {raw_sides:?}",
                        face_refs.is_empty(),
                        face_keys.is_none(),
                        raw.and_then(|r| r.operation_code),
                        operation == "new_body"
                            || !self.participants(&d.participant_bodies).is_empty(),
                        set.exact,
                        extent_read(extent, *flip)
                    );
                }
                if decoded {
                    notes.push("the profiles as decoded".to_owned());
                    // The regions its file lists, taken where the stored
                    // bodies agree (mitcad#5499).
                    if k == 0
                        && listed_keys
                            .as_ref()
                            .is_some_and(|keys| same_keys(keys, &set.keys))
                    {
                        notes.push(if rest_taken {
                            "the regions the file lists and those the stored bodies show it emptied"
                                .to_owned()
                        } else {
                            "the regions the file lists".to_owned()
                        });
                    }
                } else if sets.len() > 1 {
                    notes.push(format!("profiles {}", set.keys.join(" + ")));
                }
                // The regions the file lists, checked and not taken: why
                // (mitcad#5733).
                if k == 0
                    && let Some(why) = &listed_why
                {
                    notes.push(format!("the regions the file lists are not taken: {why}"));
                }
                if !notes.is_empty() {
                    c.note = Some(notes.join("; "));
                }
                // The file's profiles from several sketches (mitcad#3770):
                // their curves as one profile, before the regions of the
                // one sketch alone.
                if decoded && let Some((entries, area)) = &curve_profile {
                    let mut m = c.clone();
                    if let Some(o) = m.defs[0].as_object_mut() {
                        o.remove("profiles");
                    }
                    m.defs[0]["profile_curves"] = json!(entries);
                    m.predicted = sign.zip(*swept).map(|(s, l)| s * l * area);
                    let mut notes = notes.clone();
                    notes.push(format!(
                        "the profiles of {} sketches as one profile of their curves",
                        entries.len()
                    ));
                    m.note = Some(notes.join("; "));
                    candidates.extend(with_participants(&m, &participant_options));
                }
                candidates.extend(with_participants(&c, &participant_options));
                // The file joins a tool that touches the body only along an
                // edge to it as one body; MitCad's join makes it a body of
                // its own.
                if decoded
                    && set.keys.len() == 1
                    && let Some((target, change)) = &joined_apart
                    && let Some(length) = swept
                    && adds_whole_prism(*change, length * set.area)
                {
                    candidates.push(joined_at_an_edge(&c, target));
                }
                // Which side of an open chain the file's side one is: the
                // other one is tried next (the history settles it).
                if wall_curves.is_some() {
                    let other = |l: &Value| match l.as_str() {
                        Some("side1") => Some(json!("side2")),
                        Some("side2") => Some(json!("side1")),
                        _ => None,
                    };
                    let mut o = c.clone();
                    let mut changed = false;
                    if let Some(l) = other(&o.defs[0]["thin"]["location"]) {
                        o.defs[0]["thin"]["location"] = l;
                        changed = true;
                    }
                    if let Some(l) = other(&o.defs[0]["thin"]["side2"]["location"]) {
                        o.defs[0]["thin"]["side2"]["location"] = l;
                        changed = true;
                    }
                    if changed {
                        o.first = false;
                        o.guess = true;
                        o.input_provenance = InputProvenance::Inferred;
                        candidates.extend(with_participants(&o, &participant_options));
                    }
                }
                if join_as_new {
                    let mut n = c.clone();
                    n.defs[0]["operation"] = json!("new_body");
                    n.guess = true;
                    n.input_provenance = InputProvenance::Inferred;
                    n.first = false;
                    notes.push("a join that touches no body: a new body".to_owned());
                    n.note = Some(notes.join("; "));
                    candidates.push(n);
                }
                // The cut's own record does not tell it from a cut that
                // takes material away: only the state shows its tool kept
                // as bodies of their own, the component's bodies as they
                // were (mitcad#4300: two cuts' parts in a sheet-metal
                // component, one where its tool goes into the sheet, which
                // the file left whole). After the cut's own definitions.
                if cut_as_new {
                    let mut n = c.clone();
                    n.defs[0]["operation"] = json!("new_body");
                    if let Some(o) = n.defs[0].as_object_mut() {
                        o.remove("participants");
                    }
                    n.predicted = c.predicted.map(f64::abs);
                    n.guess = true;
                    n.input_provenance = InputProvenance::Inferred;
                    n.first = false;
                    let mut notes = notes.clone();
                    notes.push(
                        "the file's state keeps every body as it was and the cut's tool as \
                         bodies of their own: a new body"
                            .to_owned(),
                    );
                    n.note = Some(notes.join("; "));
                    candidates.push(n);
                }
            }
        }
        if let Some(keys) = &face_keys {
            for c in &mut candidates {
                with_face_regions(c, &sketch_uid, keys);
            }
        }
        let mut all = faces;
        all.extend(candidates);
        let key = |c: &Candidate| c.defs.iter().map(Value::to_string).collect::<Vec<_>>();
        if decoded_only {
            // The decoded profiles' definitions that come first among all
            // (`Candidate::first`); the others after.
            all.retain(|c| c.first);
            // A profile whose curves are gone: read from the history, after
            // the decoded definitions.
            all.extend(curves_gone);
            if all.is_empty() {
                return self.extrude(index, item, d);
            }
            // (Without the probes, which settle the change a region set
            // makes, the prism's volume is no estimate to rank them by or
            // leave them out for: they keep their order.)
            for c in &mut all {
                c.predicted = None;
            }
            if let Some(g) = self.guesses.as_mut() {
                g.seen = all.iter().map(key).collect();
            }
            return Ok(all);
        }
        // (`Candidate::first`: before the guesses ranked by their volumes.)
        all.extend(curves_gone);
        if let Some(g) = self.guesses.as_mut() {
            g.done = true;
            all.retain(|c| !g.seen.contains(&key(c)));
        }
        Ok(all)
    }

    /// The faces of bodies an extrusion's profile selects (mitcad#169),
    /// each with its area (mm²), as the replay has them; none unless every
    /// one is found. A face without a point, held by no state of the file,
    /// is the one `by_name` gives for it, if any.
    fn profile_faces(
        &self,
        faces: &[Reference],
        participants: &[BodyUid],
        by_name: &dyn Fn(&Fingerprint) -> Option<(BodyUid, FaceName)>,
    ) -> Vec<(BodyUid, FaceName, f64)> {
        let kernel = self.doc.kernel();
        let mut out = Vec::new();
        for f in faces {
            let Reference::Face(fp) = f else {
                return Vec::new();
            };
            // A face of the bodies the extrusion works on first: where
            // another body has a face through the same point and plane (a
            // body the extrusion's own lies against), the faces' order
            // chose either, and half of a cut's ten profile faces went to
            // the other body (mitcad#325).
            let resolved = refs::resolve_face_where(self.doc, fp, &|b| participants.contains(&b))
                .or_else(|| refs::resolve_face(self.doc, fp))
                .or_else(|| by_name(fp));
            let found = resolved.and_then(|(body, face)| {
                // (A body of a component of another document too.)
                let shape = crate::body_scope::shape(self.doc, body)?;
                let info = kernel.faces(shape).ok()?.into_iter().find(|x| {
                    x.names
                        .first()
                        .and_then(|n| n.parse::<FaceName>().ok())
                        .as_ref()
                        == Some(&face)
                })?;
                // A plane, or a flat face stored as a spline (an imported
                // part's face, mitcad#4212), which the kernel gives a plane.
                let flat = info.surface == "plane" || kernel.face_plane(shape, &face).is_ok();
                flat.then_some((body, face, info.area))
            });
            match found {
                Some(f) => {
                    if crate::tracing() {
                        eprintln!(
                            "import: the profile selects {} of {} ({:.4} mm²)",
                            f.1, f.0, f.2
                        );
                    }
                    // The occurrence the reference found it in, for its
                    // projection (a body of another document's part).
                    self.hint_path(fp, f.0);
                    out.push(f);
                }
                None => {
                    if crate::tracing() {
                        eprintln!(
                            "import: a face the profile selects is not a plane of the replay"
                        );
                        self.trace_unfound_face(fp);
                    }
                    return Vec::new();
                }
            }
        }
        out
    }

    /// The faces of bodies an extrusion's profile selects besides its
    /// sketch's regions (mitcad#169), projected into that sketch (linked; a
    /// face of another component through its occurrence, placed once), as
    /// the file's extrusion takes them: the keys of the sketch's regions on
    /// the faces. Only into a sketch no other feature uses yet (the
    /// projections split its regions, so earlier features' region keys
    /// would change); None (nothing changed) when one does, a projection
    /// fails, or the regions on the faces do not make up their area.
    fn faces_into_sketch(
        &mut self,
        index: i64,
        sketch: i64,
        faces: &[(BodyUid, FaceName, f64)],
    ) -> Option<Vec<String>> {
        let uid = self.sketches.get(&sketch)?.uid;
        if let Some(user) = self
            .doc
            .features()
            .find(|f| f.uid != uid && f.def.references().features.contains(&uid))
        {
            if crate::tracing() {
                eprintln!(
                    "import: the faces cannot be projected into the sketch: {} uses it",
                    user.uid
                );
            }
            return None;
        }
        let depth = self.doc.undo_depth();
        let projected = self.project_faces(uid, faces);
        if projected.is_none() && crate::tracing() {
            eprintln!("import: projecting the profile's faces into the sketch failed");
        }
        let keys = projected.and_then(|()| self.regions_on_faces(index, uid, faces));
        if keys.is_none() && projected.is_some() && crate::tracing() {
            eprintln!("import: the sketch's regions on the faces do not make up their area");
        }
        if keys.is_none() {
            self.undo_to(depth);
        }
        keys
    }

    /// Projects the boundaries of `faces` into the sketch `uid` (linked; a
    /// face of another component through its occurrence, placed once).
    fn project_faces(&mut self, uid: FeatureUid, faces: &[(BodyUid, FaceName, f64)]) -> Option<()> {
        let component = self.doc.feature(uid)?.component;
        self.edited_in_trial();
        for (body, face, _) in faces {
            let owner = self.doc.body_component(*body)?;
            // The occurrence the file's reference found the face in
            // ([`Importer::hint_path`]: a part placed several times inside
            // another document, mitcad#4212), else the one the component has.
            let path = if owner == component {
                None
            } else if let Some(path) = self.seen_path(*body) {
                Some(path)
            } else {
                match self.doc.assembly().paths_to(owner).as_slice() {
                    [path] => Some(path.clone()),
                    _ => return None,
                }
            };
            self.doc
                .project_from(
                    uid,
                    &TopoName::Face(face.clone()),
                    Some(*body),
                    true,
                    path.as_deref(),
                    None,
                    false,
                )
                .map_err(|e| {
                    if crate::tracing() {
                        eprintln!("import: projecting {face} of {body} at {path:?}: {e}");
                    }
                })
                .ok()?;
        }
        Some(())
    }

    /// The keys of the regions of the sketch `uid` that lie on `faces` (a
    /// point inside each region on one of the faces, moved into the face's
    /// component by the placements at the item `index`); None unless they
    /// make up the faces' area (within 1e-3).
    fn regions_on_faces(
        &self,
        index: i64,
        uid: FeatureUid,
        faces: &[(BodyUid, FaceName, f64)],
    ) -> Option<Vec<String>> {
        let output = self.doc.sketch_output(uid)?;
        let component = self.doc.feature(uid)?.component;
        let kernel = self.doc.kernel();
        let mut on_faces = Vec::new();
        for (body, face, _) in faces {
            let shape = crate::body_scope::shape(self.doc, *body)?;
            let owner = self.doc.body_component(*body)?;
            let into = if owner == component {
                Transform::IDENTITY
            } else if let Some(path) = self.seen_path(*body) {
                // (The occurrence of [`Importer::project_faces`].)
                inverse(&self.doc.path_transform(&path))
                    .after(&self.placement_at(component, index)?)
            } else {
                inverse(&self.placement_at(owner, index)?)
                    .after(&self.placement_at(component, index)?)
            };
            on_faces.push((shape, face, into));
        }
        let want: f64 = faces.iter().map(|(_, _, a)| a).sum();
        let mut keys = Vec::new();
        let mut area = 0.0;
        for (region, inside) in output
            .region_info
            .iter()
            .zip(interior_points(&output.region_info))
        {
            // A sliver of a region, left where the file's sketch lines
            // nearly meet, is no part of the face (and makes the
            // extruded tool degenerate).
            if region.area < 1e-6 * want {
                continue;
            }
            let Some(inside) = inside else { continue };
            let at = output.frame.point(inside);
            let on = on_faces.iter().any(|(shape, face, into)| {
                let p = into.apply_point(at);
                kernel
                    .face_point_normal(*shape, face, p)
                    .is_ok_and(|near| geom::distance(near.point, p) < 1e-4)
            });
            if on {
                keys.push(region.profile.key.to_string());
                area += region.area;
            }
        }

        let made_up = !keys.is_empty() && (area - want).abs() <= 1e-3 * want;
        if !made_up && crate::tracing() {
            eprintln!(
                "import: the sketch's regions on the faces make up {area:.4} mm² of their {want:.4} ({} regions of {})",
                keys.len(),
                output.region_info.len()
            );
        }
        made_up.then_some(keys)
    }

    /// Extents up to an object the history may settle (an object the
    /// decoder does not name, or that did not give the state): planar faces
    /// parallel to the sketch, nearest first, and through all both ways;
    /// all guesses. `decoded` (the object the decoder named) is left out.
    fn to_object_guesses(
        &self,
        sketch: i64,
        index: i64,
        one: &Definition,
        decoded: Option<&Value>,
    ) -> Result<Vec<ExtentChoice>, String> {
        let mut extents = Vec::new();
        let frame = self
            .doc
            .sketch_output(self.sketches[&sketch].uid)
            .map(|o| o.frame)
            .ok_or("its sketch did not evaluate")?;
        let normal = geom::normal(&frame);
        // Faces of the sketch's component as they are; those of other
        // components (the file's assembly context: a cut up to another
        // part) as fixed planes where their occurrences place them in
        // the sketch's component, which the extrusion can work in, at
        // this point of the timeline (mitcad#86).
        let own = self
            .doc
            .feature(self.sketches[&sketch].uid)
            .map(|f| f.component);
        let into_own = |c: ComponentUid| {
            let own = own?;
            Some(inverse(&self.placement_at(own, index)?).after(&self.placement_at(c, index)?))
        };
        let mut faces: Vec<(f64, Value)> = refs::planar_faces(self.doc)
            .into_iter()
            .filter_map(|(body, face, p)| {
                let c = self.doc.body_component(body)?;
                if Some(c) == own {
                    let object = json!({"type": "face", "body": body.to_string(),
                                            "face": face.to_string()});
                    return Some((p.origin, p.normal, object));
                }
                let t = into_own(c)?;
                let (origin, n) = (t.apply_point(p.origin), t.apply_vector(p.normal));
                let object = json!({"type": "plane", "plane": {"origin": origin, "normal": n}});
                Some((origin, n, object))
            })
            .filter(|(_, n, _)| geom::norm(geom::cross(*n, normal)) < 1e-9)
            .map(|(origin, _, object)| (geom::dot(geom::sub(origin, frame.origin), normal), object))
            .filter(|(s, _)| s.abs() > 1e-6)
            .collect();
        faces.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
        faces.truncate(24);
        let offset = (!Self::is_zero(&one.offset))
            .then(|| self.value(&one.offset))
            .flatten();
        for (s, object) in faces {
            let mut v = json!({"type": "to_object", "object": object});
            if let Some(o) = &offset {
                v["offset"] = o.clone();
            }
            if decoded.is_some_and(|o| Self::same_object(o, &v["object"])) {
                continue;
            }
            extents.push((v, s < 0.0, true, Some(s.abs())));
        }
        // Up to the first face of a body of the component it reaches (an
        // object that is not a planar face parallel to the sketch: the next
        // face, a curved one).
        let bodies: Vec<BodyUid> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| b.uid)
            .collect();
        for body in bodies {
            if self.doc.body_component(body) != own {
                continue;
            }
            let mut v = json!({"type": "to_object",
                               "object": {"type": "body", "body": body.to_string(), "through": false}});
            if let Some(o) = &offset {
                v["offset"] = o.clone();
            }
            if decoded.is_some_and(|o| o["type"] == "body" && o["body"] == v["object"]["body"]) {
                continue;
            }
            for flip in [false, true] {
                extents.push((v.clone(), flip, true, None));
            }
        }
        for flip in [false, true] {
            extents.push((json!({"type": "through_all"}), flip, true, None));
        }
        Ok(extents)
    }

    /// Whether an extent up to the object the decoder named goes against
    /// the sketch's normal (mitcad#96): the side of the sketch's plane the
    /// object's point lies on (a face's, or a plane's origin), else the
    /// stream's flag (1: against the normal; on every extrusion up to an
    /// object of the corpus' older writers, where the stored direction is
    /// the sketch's normal). A body: the side its whole body lies on
    /// ([`Importer::body_side_flip`], mitcad#4068).
    fn to_object_flip(
        &self,
        one: &Definition,
        raw: Option<&ExtrudeF3d>,
        sketch: i64,
        index: i64,
    ) -> Option<bool> {
        if let Some(Reference::Body(fp)) = one.entity.as_ref()
            && let Some(flip) = self.body_side_flip(fp, sketch, index)
        {
            return Some(flip);
        }
        let point = match one.entity.as_ref()? {
            Reference::Face(fp) => fp.point_on_face,
            Reference::ConstructionPlane(c) => c.geometry.as_ref().and_then(|g| g.origin),
            // A point the extent ends at (mitcad#1329).
            Reference::Vertex(fp) => fp.point,
            Reference::ConstructionPoint(c) => c.geometry.as_ref().and_then(|g| g.origin),
            _ => None,
        };
        let frame = self
            .doc
            .sketch_output(self.sketches[&sketch].uid)
            .map(|o| o.frame);
        if let (Some(p), Some(frame)) = (point, frame) {
            let s = geom::dot(geom::sub(geom::mm3(p), frame.origin), geom::normal(&frame));
            if s.abs() > 1e-6 {
                return Some(s < 0.0);
            }
        }
        let to_object = raw?
            .slot_roles
            .iter()
            .flatten()
            .any(|r| matches!(r, 17 | 18));
        raw?.flag.filter(|_| to_object).map(|f| f == 1)
    }

    /// Whether a body an extent runs up to lies against the sketch's normal
    /// (mitcad#4068): the body the decoder named, found by its record in the
    /// replay, wholly on one side of the sketch's plane (touching it within
    /// the import's geometric tolerance), both where their components are
    /// placed at the item. True against the normal, false along it; None
    /// for a body on both sides or not found (a body up to which an
    /// extrusion runs to its far side has no point of its own to tell the
    /// side by, as a face's point does).
    fn body_side_flip(&self, fp: &Fingerprint, sketch: i64, index: i64) -> Option<bool> {
        let (low, high) = self.body_span(fp, sketch, index)?;
        body_side(low, high, self.options.geometric_tolerance)
    }

    /// How far the body the decoder named reaches along the sketch's
    /// normal from the sketch's plane (mm, the nearest and the farthest
    /// corner of its bounding box), both where their components are placed
    /// at the item; None where the body or the sketch is not found.
    fn body_span(&self, fp: &Fingerprint, sketch: i64, index: i64) -> Option<(f64, f64)> {
        let body = self.body_ref(fp)?;
        let bounds = self
            .doc
            .kernel()
            .bounding_box(self.doc.body_shape(body)?)
            .ok()
            .flatten()?;
        let sketch_uid = self.sketches.get(&sketch)?.uid;
        let frame = self.doc.sketch_output(sketch_uid)?.frame;
        let sketch_place = self.placement_at(self.doc.feature(sketch_uid)?.component, index)?;
        let body_place = self.placement_at(self.doc.feature(body.feature)?.component, index)?;
        let frame = sketch_place.apply_frame(&frame);
        let normal = geom::normal(&frame);
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for corner in bounds.corners() {
            let s = geom::dot(
                geom::sub(body_place.apply_point(corner), frame.origin),
                normal,
            );
            low = low.min(s);
            high = high.max(s);
        }
        Some((low, high))
    }

    /// An extent up to a body whose stored solution byte says its far side
    /// (`isMinimumSolution` false, the `through` of [`Importer::extent_object`])
    /// read as the file builds it (mitcad#5183): where the body lies wholly
    /// apart from the sketch's plane, farther than the import's geometric
    /// tolerance ([`body_apart`]), the file's extrusion ends at the body's
    /// first face, so the extent is not `through`. The byte is false on
    /// nearly every extent up to an object the file writes, whatever the
    /// result; a profile on or inside the body (mitcad#4068) keeps the
    /// decoded far side. Returns whether the extent was changed.
    fn first_face_of_body_apart(
        &self,
        extent: &mut Value,
        one: &Definition,
        sketch: i64,
        index: i64,
    ) -> bool {
        if extent["type"] != "to_object"
            || extent["object"]["type"] != "body"
            || extent["object"]["through"] != true
        {
            return false;
        }
        let Some(Reference::Body(fp)) = one.entity.as_ref() else {
            return false;
        };
        let Some((low, high)) = self.body_span(fp, sketch, index) else {
            return false;
        };
        if !body_apart(low, high, self.options.geometric_tolerance) {
            return false;
        }
        extent["object"]["through"] = json!(false);
        true
    }

    /// The plane of the planar face an extent up to an object names
    /// (mitcad#96), as an extent up to that plane (mm), with the extent's
    /// offset.
    fn decoded_plane(&self, one: &Definition) -> Result<Option<Value>, String> {
        let Some(Reference::Face(fp)) = one.entity.as_ref() else {
            return Ok(None);
        };
        let Some(g) = fp
            .geometry
            .as_ref()
            .filter(|g| g.geometry_type.as_deref() == Some("Plane"))
        else {
            return Ok(None);
        };
        let (Some(origin), Some(normal)) = (g.origin, g.normal) else {
            return Ok(None);
        };
        let mut v = json!({"type": "to_object",
                           "object": {"type": "plane",
                                      "plane": {"origin": geom::mm3(origin), "normal": normal}}});
        if !Self::is_zero(&one.offset) {
            v["offset"] = self.value_or(&one.offset, "offset")?;
        }
        Ok(Some(v))
    }

    /// Whether two extent objects name the same face (a decoded one carries
    /// `chained`).
    fn same_object(a: &Value, b: &Value) -> bool {
        a["type"] == b["type"] && a["body"] == b["body"] && a["face"] == b["face"]
    }

    /// The extent of a `.ipt` surface extruded through all
    /// (`_ipt_spans_part`, mitcad#6209), and whether it goes against its
    /// sketch's normal: from one end of the component's bodies to the
    /// other, up to the outermost planar faces across the sketch's normal.
    /// (MitCad's through all ends past the bodies, where a solid's end does
    /// not matter; a surface's does.) `None` where an end is no such face.
    fn part_span(&self, sketch: FeatureUid) -> Option<(Value, bool)> {
        let frame = self.doc.sketch_output(sketch)?.frame;
        let normal = geom::normal(&frame);
        // Per side of the sketch's plane, how far its outermost face lies
        // and the face.
        let mut ends: [Option<(f64, Value)>; 2] = [None, None];
        for (body, face, plane) in refs::planar_faces(self.doc) {
            if self.doc.body_component(body) != Some(self.component) {
                continue;
            }
            let along = geom::dot(plane.normal, normal);
            if along.abs() < 1.0 - 1e-9 {
                continue;
            }
            // An end faces outwards: along the normal ahead of the other.
            let height = geom::dot(geom::sub(plane.origin, frame.origin), normal);
            let (end, reach) = if along > 0.0 {
                (&mut ends[0], height)
            } else {
                (&mut ends[1], -height)
            };
            if end.as_ref().is_none_or(|(r, _)| reach > *r) {
                *end = Some((
                    reach,
                    json!({"type": "to_object", "object": {
                        "type": "face", "body": body.to_string(),
                        "face": face.to_string(), "chained": false}}),
                ));
            }
        }
        let [Some((ahead, top)), Some((behind, bottom))] = ends else {
            return None;
        };
        // A side the part does not reach has no wall.
        let reached = refs::geometric_tolerance();
        match (ahead > reached, behind > reached) {
            (true, true) => Some((
                json!({"type": "two_sides", "side1": top, "side2": bottom}),
                false,
            )),
            (true, false) if behind.abs() <= reached => Some((top, false)),
            (false, true) if ahead.abs() <= reached => Some((bottom, true)),
            _ => None,
        }
    }

    /// Whether the extrusion goes against its sketch's normal: by the
    /// decoded direction vector when there is one (it is stored in the
    /// component's coordinates, so it tells for sketches on any plane),
    /// else by the sign the stream decoder found (axis-aligned directions).
    fn decoded_flip(&self, raw: Option<&ExtrudeF3d>, sketch: FeatureUid) -> Option<bool> {
        let raw = raw?;
        // One side through all: the stored vector points away from the
        // extrusion (every such extrusion the history settled went the
        // other way).
        let away = raw.extent_a == Some(1) && raw.extent_b == Some(0);
        let normal = self
            .doc
            .sketch_output(sketch)
            .map(|o| geom::normal(&o.frame));
        if let (Some(v), Some(n)) = (raw.direction_vector, normal) {
            let along = geom::dot(v, n);
            // A stored vector oblique to the sketch's normal tells no side
            // (mitcad#104): every such extrusion the history settled went
            // along the normal (36 with distance extents, in sketches on
            // tilted planes), against the vector's side in 8 of them.
            if !away && along.abs() > 1e-6 && along.abs() < 1.0 - 1e-6 {
                return Some(false);
            }
            if along.abs() > 1e-6 {
                return Some((along < 0.0) != away);
            }
        }
        raw.direction.flatten().map(|v| (v < 0.0) != away)
    }

    /// The extrusions of faces ([`Importer::face_profiles`]) each with the
    /// participants the file names first, then the history's, as the
    /// extrusions of sketches have them
    /// ([`Importer::participant_options`]): a join that takes in every body it
    /// touches merges bodies the file's join leaves apart.
    fn with_decoded_participants(
        &mut self,
        index: i64,
        item: &TimelineItem,
        d: &ExtrudeDetail,
        faces: Vec<Candidate>,
    ) -> Vec<Candidate> {
        if faces.is_empty() {
            return faces;
        }
        let raw = item.f3d.as_ref().and_then(|f| f.extrude.as_ref());
        let operation = Self::operation(
            d.operation
                .as_deref()
                .or(raw.and_then(|r| r.operation.clone().flatten()).as_deref()),
        );
        let options = self.participant_options_in(
            index,
            &d.participant_bodies,
            operation,
            Some(self.component),
        );
        faces
            .into_iter()
            .flat_map(|c| {
                options
                    .iter()
                    .enumerate()
                    .map(|(i, participants)| {
                        let mut c = c.clone();
                        if i > 0 {
                            c.input_provenance = InputProvenance::Inferred;
                        }
                        if !participants.is_empty() {
                            for def in &mut c.defs {
                                if def["type"] == "extrude" {
                                    def["participants"] = json!(participants);
                                }
                            }
                        }
                        c
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// An extrusion's start as the model's `start`: an offset from the
    /// profile's plane, or an object (a face or plane) and an offset from
    /// it; `None` on the profile's plane.
    pub(crate) fn extrude_start(&self, d: &ExtrudeDetail) -> Result<Option<Value>, String> {
        Ok(match d.start_extent.as_ref() {
            Some(s) if s.definition_type.as_deref() == Some("OffsetStartDefinition") => {
                Some(json!({"type": "offset", "offset": self.value_or(&s.offset, "start offset")?}))
            }
            Some(s) if s.definition_type.as_deref() == Some("FromEntityStartDefinition") => {
                let object = self
                    .extent_object(&s.entity, s)
                    .ok_or("the start object was not found")?;
                let mut v = json!({"type": "object", "object": object});
                if !Self::is_zero(&s.offset) {
                    v["offset"] = self.value_or(&s.offset, "start offset")?;
                }
                Some(v)
            }
            _ => None,
        })
    }

    /// A new body extruded from a face that no state of the file's history
    /// holds but the file keeps as a stored copy (`_f3d.stored_copy`,
    /// mitcad#4225): the face was picked before edits took it away (an
    /// earlier extrusion that joined other bodies then, and so had other
    /// faces), and the file goes on extruding the face from its cache (the
    /// input's state says its reference is lost and the cache is used). A
    /// base feature brings the stored face in, the extrusion takes it as
    /// its profile (`profile_face`) along the direction the file stores, by
    /// the decoded distance and taper, and the face's sheet leaves the
    /// design again (`remove_body`): the file's design has no such body.
    /// One side by a distance only; joins and cuts, whose bodies the sheet
    /// would be among, are not translated this way.
    fn stored_face_profiles(
        &mut self,
        item: &TimelineItem,
        d: &ExtrudeDetail,
        face: &Reference,
    ) -> Vec<Candidate> {
        let Reference::Face(fp) = face else {
            return Vec::new();
        };
        let Some(source) = fp.f3d.as_ref().and_then(|f| f.stored_copy.clone()) else {
            return Vec::new();
        };
        let Some(one) = d.extent_one.as_ref() else {
            return Vec::new();
        };
        if d.extent_type
            .as_deref()
            .is_some_and(|k| !k.starts_with("OneSide"))
            || one.definition_type.as_deref() != Some("DistanceExtentDefinition")
        {
            return Vec::new();
        }
        let raw = item.f3d.as_ref().and_then(|f| f.extrude.as_ref());
        let operation = Self::operation(
            d.operation
                .as_deref()
                .or(raw.and_then(|r| r.operation.clone().flatten()).as_deref()),
        );
        if operation != "new_body" {
            return Vec::new();
        }
        let Ok(distance) = self.value_or(&one.distance, "distance") else {
            return Vec::new();
        };
        let length = param(&one.distance)
            .and_then(|p| p.value)
            .map(|v| mm(v).abs());
        let taper = self.taper_of(&d.taper_angle_one);
        let mut extent = json!({"type": "distance", "distance": distance});
        if let Some(t) = &taper {
            extent["taper"] = t.clone();
        }
        let Some(copy) = self.oracle.stored_copy(&source) else {
            return Vec::new();
        };
        let kernel = self.doc.kernel();
        // One planar face (where the kernel lists faces): its area times the
        // distance is the new body's volume.
        let area = match kernel.faces(&copy.shape) {
            Ok(faces) => match &faces[..] {
                [f] if f.surface == "plane" => Some(f.area).filter(|a| *a > 0.0),
                _ => return Vec::new(),
            },
            Err(_) => None,
        };
        let Ok(data) = kernel.brep_data(&copy.shape) else {
            return Vec::new();
        };
        let predicted = match (area, length, &taper) {
            (Some(a), Some(l), None) => Some(a * l),
            _ => None,
        };
        let base = json!({"type": "base",
            "bodies": [{"brep": mitcad_model::features::Brep::new(data)}],
            "source": format!("{} ({source})", self.report.label)});
        let remove = json!({"type": "remove_body", "bodies": ["$0.b0"]});
        // Along the direction the file stores, read; the other way, which
        // only the history can choose, after it. Without a stored
        // direction, along the face's normal either way.
        let direction = raw.and_then(|r| r.direction_vector);
        [false, true]
            .into_iter()
            .map(|flip| {
                let mut extrude = json!({"type": "extrude",
                    "profile_face": {"body": "$0.b0", "face": "$0:import(0)"},
                    "extent": extent.clone(), "flip": flip, "operation": operation});
                if let Some(v) = direction {
                    extrude["direction"] = json!(v);
                }
                Candidate {
                    core: CandidateCore::of(vec![base.clone(), extrude, remove.clone()]),
                    note: Some(STORED_PROFILE_FACE.to_owned()),
                    guess: false,
                    predicted,
                    input_provenance: if direction.is_some() && !flip {
                        InputProvenance::Read
                    } else {
                        InputProvenance::Inferred
                    },
                    first: true,
                    along_vectors: false,
                }
            })
            .collect()
    }

    /// Extrusions of planar faces of bodies (.f3d designs extrude faces
    /// too): the faces the decoder found in the profile (`decoded`,
    /// mitcad#169), all together, else the faces of the item's component
    /// whose area times the distance is the volume the history state adds
    /// or removes, each on its own. Each face is a sketch on the face with
    /// its boundary projected (linked, so it follows the face) and its
    /// region extruded, outwards first for a new body or a join, inwards
    /// first for a cut, and for a new body the side where the state's new
    /// body is. Distance extents only. The faces found by their areas are
    /// guesses the history checks. `made`: the decoded faces' sketch made
    /// already ([`Importer::part_face_sketch`]).
    fn face_profiles(
        &mut self,
        index: i64,
        item: &TimelineItem,
        d: &ExtrudeDetail,
        decoded: &[(BodyUid, FaceName, f64)],
        faces_read: bool,
        made: Option<&FaceSketch>,
    ) -> Vec<Candidate> {
        if !self.oracle.enabled && decoded.is_empty() {
            return Vec::new();
        }
        let Some(one) = d.extent_one.as_ref() else {
            return Vec::new();
        };
        if d.extent_type
            .as_deref()
            .is_some_and(|k| !k.starts_with("OneSide"))
        {
            return Vec::new();
        }
        let raw = item.f3d.as_ref().and_then(|f| f.extrude.as_ref());
        let operation = Self::operation(
            d.operation
                .as_deref()
                .or(raw.and_then(|r| r.operation.clone().flatten()).as_deref()),
        );
        if operation == "intersect" {
            return Vec::new();
        }
        // The decoded faces go up to an object or through all too (their
        // extent as a sketch's regions take it, the side read where the
        // file gives it); the faces guessed by their prisms' volumes take a
        // distance only.
        if one.definition_type.as_deref() != Some("DistanceExtentDefinition") {
            return self.face_profiles_without_distance(index, d, raw, operation, decoded, made);
        }
        // A distance, its length known.
        let (length, extent_value): (Option<f64>, Value) = {
            let (Some(length), Ok(distance)) = (
                param(&one.distance)
                    .and_then(|p| p.value)
                    .map(|v| mm(v).abs()),
                self.value_or(&one.distance, "distance"),
            ) else {
                return Vec::new();
            };
            (Some(length), distance)
        };
        if length.is_some_and(|l| l < 1e-9) {
            return Vec::new();
        }
        // The history's change and the new body's centre (for the side of
        // a new body), where the history has them.
        let mut change = None;
        let mut new_body = None;
        if self.oracle.enabled {
            let state = self
                .oracle
                .item_state(index)
                .unwrap_or_else(|| self.oracle.next_index());
            if let Some(target) = self.oracle.try_sigs(self.doc.kernel(), state) {
                let current = self.current_sigs();
                let c = target.iter().map(|s| s.volume).sum::<f64>()
                    - current.iter().map(|s| s.volume).sum::<f64>();
                if c.abs() >= 1e-9 && (operation == "cut") == (c < 0.0) {
                    change = Some(c);
                    let mut used = vec![false; current.len()];
                    new_body = target
                        .iter()
                        .filter(|t| {
                            match (0..current.len()).find(|&j| !used[j] && current[j].same(t)) {
                                Some(j) => {
                                    used[j] = true;
                                    false
                                }
                                None => true,
                            }
                        })
                        .find(|t| ((t.volume - c.abs()) / c.abs()).abs() < 0.02)
                        .map(|t| t.center);
                }
            }
        }
        let sign = if operation == "cut" { -1.0 } else { 1.0 };
        // The extrusion's taper goes with the faces too; a tapered
        // extrusion is no prism, so its volume is not the area times the
        // length.
        let taper = self.taper_of(&d.taper_angle_one);
        let mut extent = if length.is_some() {
            json!({"type": "distance", "distance": extent_value})
        } else {
            extent_value.clone()
        };
        if length.is_some()
            && let Some(t) = &taper
        {
            extent["taper"] = t.clone();
        }
        let predicted = |area: f64| length.filter(|_| taper.is_none()).map(|l| sign * area * l);
        // Where the extrusion starts (mitcad#641: a face's prism that
        // starts on another face).
        let Ok(start) = self.extrude_start(d) else {
            return Vec::new();
        };
        let with_start = |mut def: Value| {
            if let Some(s) = &start {
                def["start"] = s.clone();
            }
            def
        };
        // A one-sided distance goes along the sketch's normal where the
        // stream's extent kinds say so (as for the sketch's regions).
        let distance_side_read = raw
            .and_then(|r| r.sides.as_deref())
            .and_then(|s| <[u32; 2]>::try_from(s).ok())
            == Some([1, 0]);
        // An extent up to an object goes towards the side of the profile's
        // plane the object lies on (as for the sketch's regions).
        let to_object_sides = raw
            .and_then(|r| r.sides.as_deref())
            .and_then(|s| <[u32; 2]>::try_from(s).ok())
            == Some([2, 0]);
        let object_point = match one.entity.as_ref() {
            Some(Reference::Face(fp)) if length.is_none() => fp.point_on_face.map(geom::mm3),
            _ => None,
        };
        let mut out = Vec::new();
        // The faces as decoded, all in one extrusion (mitcad#169).
        let sketch = match made {
            Some(m) => Some(m.clone()),
            None => (!decoded.is_empty())
                .then(|| self.face_sketch(index, decoded))
                .flatten(),
        };
        if let Some((sketch, keys, centre, normal)) = sketch {
            let area: f64 = decoded.iter().map(|(_, _, a)| a).sum();
            let mut flips = if operation == "cut" {
                [true, false]
            } else {
                [false, true]
            };
            if let (Some(c), Some(length)) = (new_body, length) {
                let at = |flip: bool| {
                    let s = if flip { -0.5 } else { 0.5 };
                    geom::distance(geom::add(centre, geom::scale(normal, s * length)), c)
                };
                if at(true) < at(false) {
                    flips = [true, false];
                }
            }
            // The bodies it joins or cuts as decoded first.
            let options = self.participant_options_in(
                index,
                &d.participant_bodies,
                operation,
                Some(self.component),
            );
            let side_read = |flip: bool| {
                faces_read
                    && ((distance_side_read && !flip)
                        || (to_object_sides
                            && object_point.is_some_and(|p| {
                                let s = geom::dot(geom::sub(p, centre), normal);
                                s.abs() > 1e-6 && (s < 0.0) == flip
                            })))
            };
            // One face by a distance from it: the face itself as the
            // profile (`profile_face`, mitcad#641), which follows the face
            // when the model changes as the file's face profile does; a
            // sketch of its boundary follows only while the face's edges
            // come back as they were.
            if let [(body, face, area)] = decoded
                && start.is_none()
                && length.is_some()
                && self.doc.body_component(*body) == Some(self.component)
            {
                out.extend(flips.into_iter().flat_map(|flip| {
                    let c = Candidate {
                        core: CandidateCore::of(vec![json!({"type": "extrude",
                            "profile_face": {"body": body.to_string(), "face": face.to_string()},
                            "extent": extent.clone(), "flip": flip, "operation": operation})]),
                        note: Some("the face of its profile as decoded".to_owned()),
                        guess: false,
                        predicted: predicted(*area),
                        input_provenance: if side_read(flip) {
                            InputProvenance::Read
                        } else {
                            InputProvenance::Inferred
                        },
                        first: true,
                        along_vectors: false,
                    };
                    with_participants(&c, &options)
                }));
            }
            out.extend(flips.into_iter().flat_map(|flip| {
                let defs = on_face_sketch(&sketch, |on| {
                    let profiles: Vec<Value> = keys
                        .iter()
                        .map(|key| json!({"sketch": on, "region": key}))
                        .collect();
                    with_start(json!({"type": "extrude", "profiles": profiles,
                           "extent": extent.clone(),
                           "flip": flip, "operation": operation}))
                });
                let c = Candidate {
                    core: CandidateCore::of(defs),
                    note: Some("the faces of its profile as decoded".to_owned()),
                    guess: false,
                    predicted: predicted(area),
                    // The faces, the distance and the taper are decoded; the
                    // side is read from the stream's sides, else chosen by
                    // the history.
                    input_provenance: if side_read(flip) {
                        InputProvenance::Read
                    } else {
                        InputProvenance::Inferred
                    },
                    first: true,
                    along_vectors: false,
                };
                with_participants(&c, &options)
            }));
        }
        let Some(change) = change else {
            return out;
        };
        // The faces found by their prisms' volumes are for untapered
        // extrusions by a distance.
        let Some(length) = length.filter(|_| taper.is_none()) else {
            return out;
        };
        let kernel = self.doc.kernel();
        // Faces by how close their prism comes to the change.
        let mut faces: Vec<(f64, BodyUid, FaceName, f64)> = Vec::new();
        for body in crate::body_scope::bodies(self.doc) {
            if self.doc.body_component(body.uid) != Some(self.component) {
                continue;
            }
            // (A kernel call per body, mitcad#82.)
            crate::tick();
            let Ok(list) = kernel.faces(body.shape) else {
                continue;
            };
            for f in list.iter().filter(|f| f.surface == "plane") {
                let Some(name) = f.names.first().and_then(|n| n.parse::<FaceName>().ok()) else {
                    continue;
                };
                let off = (f.area * length - change.abs()).abs() / change.abs();
                if off < 0.02 {
                    faces.push((off, body.uid, name, f.area));
                }
            }
        }
        faces.sort_by(|a, b| a.0.total_cmp(&b.0));
        faces.truncate(6);
        for (_, body, face, area) in faces {
            let Some((sketch, keys, centre, normal)) =
                self.face_sketch(index, &[(body, face.clone(), area)])
            else {
                continue;
            };
            let profiles: Vec<Value> = keys
                .iter()
                .map(|key| json!({"sketch": "$0", "region": key}))
                .collect();
            // Outwards (along the face's normal) first, except for a cut.
            let mut flips = if operation == "cut" {
                [true, false]
            } else {
                [false, true]
            };
            if let Some(c) = new_body {
                let at = |flip: bool| {
                    let s = if flip { -0.5 } else { 0.5 };
                    geom::distance(geom::add(centre, geom::scale(normal, s * length)), c)
                };
                if at(true) < at(false) {
                    flips = [true, false];
                }
            }
            for flip in flips {
                out.push(Candidate {
                    core: CandidateCore::of(vec![
                        sketch.clone(),
                        with_start(json!({"type": "extrude", "profiles": profiles,
                               "extent": {"type": "distance", "distance": extent_value},
                               "flip": flip, "operation": operation})),
                    ]),
                    note: Some(format!(
                        "profile not decoded: face {face} of {body} checked against the history"
                    )),
                    guess: true,
                    predicted: Some(sign * area * length),
                    input_provenance: InputProvenance::Inferred,
                    first: false,
                    along_vectors: false,
                });
            }
        }
        out
    }

    /// The faces an extrusion's profile selects (as decoded, mitcad#169)
    /// through all or up to an object: one sketch on them as for a
    /// distance, the extent as the file's (up to a planar face the replay
    /// does not have as it is, its plane), with the bodies it joins or cuts
    /// as decoded first. The side read first: through all, its direction
    /// flag (against the faces' normal when negative), up to an object, the
    /// side of the faces' plane the object lies on; the other side after it.
    fn face_profiles_without_distance(
        &mut self,
        index: i64,
        d: &ExtrudeDetail,
        raw: Option<&ExtrudeF3d>,
        operation: &str,
        decoded: &[(BodyUid, FaceName, f64)],
        made: Option<&FaceSketch>,
    ) -> Vec<Candidate> {
        let Some(one) = d.extent_one.as_ref() else {
            return Vec::new();
        };
        if decoded.is_empty() {
            return Vec::new();
        }
        let extent = match self.side(one, &d.taper_angle_one) {
            Ok(Some((v, flip))) => Some((v, flip)),
            Ok(None) => None,
            Err(_) => self.decoded_plane(one).ok().flatten().map(|mut v| {
                if let Some(t) = self.taper_of(&d.taper_angle_one) {
                    v["taper"] = t;
                }
                (v, None)
            }),
        };
        let Some((extent, flag_flip)) = extent else {
            return Vec::new();
        };
        let made = match made {
            Some(m) => Some(m.clone()),
            None => self.face_sketch(index, decoded),
        };
        let Some((sketch, keys, centre, normal)) = made else {
            return Vec::new();
        };
        let read_flip = match extent["type"].as_str() {
            Some("through_all") => flag_flip,
            Some("to_object") => {
                let point = match one.entity.as_ref() {
                    Some(Reference::Face(fp)) => fp.point_on_face,
                    Some(Reference::ConstructionPlane(c)) => {
                        c.geometry.as_ref().and_then(|g| g.origin)
                    }
                    _ => None,
                };
                point
                    .map(|p| geom::dot(geom::sub(geom::mm3(p), centre), normal))
                    .filter(|s| s.abs() > 1e-6)
                    .map(|s| s < 0.0)
                    .or_else(|| {
                        let to_object = raw?
                            .slot_roles
                            .iter()
                            .flatten()
                            .any(|r| matches!(r, 17 | 18));
                        raw?.flag.filter(|_| to_object).map(|f| f == 1)
                    })
            }
            _ => None,
        };
        let first = read_flip.unwrap_or(operation == "cut");
        let options = self.participant_options_in(
            index,
            &d.participant_bodies,
            operation,
            Some(self.component),
        );
        let mut out = Vec::new();
        for flip in [first, !first] {
            let defs = on_face_sketch(&sketch, |on| {
                let profiles: Vec<Value> = keys
                    .iter()
                    .map(|key| json!({"sketch": on, "region": key}))
                    .collect();
                let mut def = json!({"type": "extrude", "profiles": profiles, "extent": extent,
                                     "flip": flip, "operation": operation});
                if let Ok(links) = self.object_links(self.component, &def)
                    && !links.is_empty()
                {
                    def["object_links"] = Value::Object(links);
                }
                def
            });
            let read = read_flip == Some(flip);
            let c = Candidate {
                core: CandidateCore::of(defs),
                note: Some("the faces of its profile as decoded".to_owned()),
                guess: !read,
                predicted: None,
                input_provenance: if read {
                    InputProvenance::Read
                } else {
                    InputProvenance::Inferred
                },
                first: true,
                along_vectors: false,
            };
            out.extend(with_participants(&c, &options));
        }
        out
    }

    /// A sketch on the first of `faces` (planar faces of bodies of the
    /// item's component) with the faces' boundaries projected (linked), as
    /// a definition, with the keys of its regions on the faces, the first
    /// one's centre and the sketch's normal; None when the regions on the
    /// faces do not make up their area (a face not in the first one's
    /// plane, say).
    fn face_sketch(
        &mut self,
        index: i64,
        faces: &[(BodyUid, FaceName, f64)],
    ) -> Option<FaceSketch> {
        let depth = self.doc.undo_depth();
        let sketch = self
            .make_face_sketch(index, faces)
            .and_then(|(uid, keys, centre, normal)| {
                let params = self.doc.parameters();
                let def = self
                    .doc
                    .feature(uid)?
                    .def
                    .map_params(&mut |_, id| Ok::<_, ()>(params.name(*id)))
                    .ok()?;
                Some((serde_json::to_value(&def).ok()?, keys, centre, normal))
            });
        self.undo_to(depth);
        sketch
    }

    /// The sketch of [`Importer::face_sketch`] added at the marker: its
    /// uid, the keys of its regions on the faces, the first one's centre
    /// and the sketch's normal. A face of another component's body is the
    /// sketch's plane through that component's occurrence (`plane_link`:
    /// the one its reference names, else its only one), as its projections
    /// are. None (perhaps with a
    /// feature added) when it does not come out.
    fn make_face_sketch(
        &mut self,
        index: i64,
        faces: &[(BodyUid, FaceName, f64)],
    ) -> Option<MadeFaceSketch> {
        let (body, face, _) = faces.first()?;
        let mut plane = json!({"type": "sketch", "plane": {"face": face.to_string(), "body": body.to_string()}});
        if let Some(owner) = self
            .doc
            .body_component(*body)
            .filter(|c| *c != self.component)
        {
            // The occurrence the file's reference found the face in, else
            // the component's one (as [`Importer::project_faces`] takes it).
            let path = match self.seen_path(*body) {
                Some(path) => path,
                None => match self.doc.assembly().paths_to(owner).as_slice() {
                    [path] => path.clone(),
                    _ => return None,
                },
            };
            plane["plane_link"] = linked::link(&path, &self.sketch_target()?);
        }
        let uid = self.add(&plane, None).ok()?;
        self.project_faces(uid, faces)?;
        let keys = self.regions_on_faces(index, uid, faces)?;
        let output = self.doc.sketch_output(uid)?;
        let first = output
            .region_info
            .iter()
            .find(|r| r.profile.key.to_string() == keys[0])?;
        let centre = output.frame.point(first.centroid);
        let normal = geom::normal(&output.frame);
        Some((uid, keys, centre, normal))
    }

    /// The profile faces of a part of an item in another component
    /// (`_f3d.part_of`, mitcad#169) that the replay no longer has: faces of
    /// a body the item's own operation took away (a cut from a face of the
    /// item's own body that goes on into another component's body,
    /// mitcad#1347). The file makes such a feature's tool once, before any
    /// of its operations, so the part takes its profile where the item's
    /// operation stands: with the timeline marker before the item's last
    /// feature, the faces as the profile names them, whether they are read
    /// (each the only face that fits), and a sketch on them made there. The
    /// sketch stays in the timeline, before the item's operation, as one of
    /// the part's features; the part's extrusion of its regions comes after
    /// the item's. None where the faces are not there either.
    fn part_face_sketch(
        &mut self,
        index: i64,
        item: &TimelineItem,
        face_refs: &[Reference],
        participants: &[BodyUid],
    ) -> Option<PartFaceSketch> {
        let of = item.f3d.as_ref()?.part_of?;
        // (Made already, when the part is tried again.)
        if let Some(made) = self.part_sketches.get(&index).filter(|m| {
            m.2.0
                .as_str()
                .and_then(|u| u.parse::<FeatureUid>().ok())
                .is_some_and(|u| self.doc.feature(u).is_some())
        }) {
            return Some(made.clone());
        }
        if self.doc.marker() != self.doc.features().count() {
            return None;
        }
        let master: Vec<FeatureUid> = self
            .report
            .items
            .iter()
            .find(|r| r.index == of)?
            .features
            .iter()
            .filter_map(|f| f.parse().ok())
            .collect();
        let at = self
            .doc
            .features()
            .enumerate()
            .filter(|(_, f)| master.contains(&f.uid))
            .map(|(i, _)| i)
            .max()?;
        let depth = self.doc.undo_depth();
        if self.doc.set_marker(at).is_err() {
            self.undo_to(depth);
            return None;
        }
        let made = self.part_face_sketch_here(index, face_refs, participants);
        let end = self.doc.features().count();
        let Some(made) = made.filter(|_| self.doc.set_marker(end).is_ok()) else {
            self.undo_to(depth);
            return None;
        };
        if crate::tracing() {
            eprintln!(
                "import: item {index}: its profile taken before item {of}'s operation (faces {}), sketched as {}",
                made.0
                    .iter()
                    .map(|(b, f, _)| format!("{f} of {b}"))
                    .collect::<Vec<_>>()
                    .join(", "),
                made.2.0
            );
        }
        if let (Some(r), Some(uid)) = (
            self.report.items.iter_mut().find(|r| r.index == index),
            made.2.0.as_str(),
        ) {
            r.features.push(uid.to_owned());
        }
        self.part_sketches.insert(index, made.clone());
        Some(made)
    }

    /// [`Importer::part_face_sketch`] at the marker as it is.
    fn part_face_sketch_here(
        &mut self,
        index: i64,
        face_refs: &[Reference],
        participants: &[BodyUid],
    ) -> Option<PartFaceSketch> {
        let faces = self.profile_faces(face_refs, participants, &|_| None);
        if faces.is_empty() {
            return None;
        }
        let read = faces.iter().zip(face_refs).all(|((body, face, _), r)| {
            matches!(r, Reference::Face(fp)
                    if refs::face_resolved_uniquely(self.doc, fp, (*body, face)))
        });
        let (uid, keys, centre, normal) = self.make_face_sketch(index, &faces)?;
        Some((faces, read, (json!(uid.to_string()), keys, centre, normal)))
    }

    fn revolve(&mut self, index: i64, d: &RevolveDetail) -> Result<Vec<Candidate>, String> {
        // A surface revolution of regions (mitcad#455).
        let surface = d.is_solid == Some(false);
        let profiles = profiles_of(&d.profile, &d.other);
        let (sketch, last_sketch) = self.profile_sketch(&profiles, index)?;
        let mut sets = self.region_sets(&profiles, sketch, None, None)?;
        // The regions the decoded profile loops select first (mitcad#96).
        let mapped = self.mapped_first(&mut sets, &d.other, sketch);
        let info = self.sketches[&sketch].clone();
        let axes = self.revolve_axes(&d.axis, &info)?;
        let operation = self.operation_here(d.operation.as_deref());
        let participant_options =
            self.participant_options(index, &d.participant_bodies, operation, info.uid);
        let met_no_body = operation == "join" && !surface && self.join_met_no_body(index);
        let ext = d
            .extent_definition
            .clone()
            .or(d.extent_one.clone())
            .unwrap_or_default();
        // Each extent, whether it is a guess, and for a turn whose sense the
        // regions' side of the axis tells (a one-angle turn that is not a
        // full one, mitcad#4648; two sides of different angles, mitcad#4779)
        // the side it fits: `true` where the right hand turn about MitCad's
        // axis moves the regions away from the sketch's normal.
        let mut extents: Vec<(Value, bool, Option<bool>)> = Vec::new();
        // The extent is read when the stream says whether it is symmetric
        // (two angles, or symmetric) and, for one angle, no direction is
        // needed: a full turn. A partial one-angle turn, and two sides of
        // different angles, are read where the regions give their sense
        // (`side_sense` below).
        let extent_read;
        let mut side_sense = false;
        match ext.definition_type.as_deref() {
            Some("AngleExtentDefinition") | None if ext.angle.is_some() => {
                let angle = self.value_or(&ext.angle, "angle")?;
                if ext.is_symmetric == Some(true) {
                    extents.push((json!({"type": "symmetric", "angle": angle}), false, None));
                    extent_read = true;
                } else {
                    let full = param(&ext.angle)
                        .and_then(|p| p.value)
                        .is_some_and(|a| (a.abs() - std::f64::consts::TAU).abs() < 1e-9);
                    extents.push((
                        json!({"type": "angle", "angle": angle}),
                        false,
                        (!full).then_some(false),
                    ));
                    extent_read = full && ext.is_symmetric == Some(false);
                    side_sense = !full && ext.is_symmetric == Some(false);
                    if !full {
                        // The file's angle and its negation: which one turns
                        // the file's way follows from the regions' side of
                        // the axis line (`RegionSet::negated_turn`); where
                        // that does not tell, the negation is a guess.
                        if let Some(name) = angle.as_str() {
                            extents.push((
                                json!({"type": "angle", "angle": format!("-{name}")}),
                                true,
                                Some(true),
                            ));
                        } else if let Some(v) = angle.as_f64() {
                            extents.push((json!({"type": "angle", "angle": -v}), true, Some(true)));
                        }
                        if ext.is_symmetric.is_none() {
                            extents.push((
                                json!({"type": "symmetric", "angle": angle}),
                                true,
                                None,
                            ));
                        }
                    }
                }
            }
            Some(_) if ext.angle_one.is_some() => {
                // The file turns its first side the way it turns a one-angle
                // revolve's positive angle (mitcad#3975: the reference
                // models' one-angle and two-sided revolves agree), so that
                // the profile moves toward the sketch's normal (mitcad#4648,
                // mitcad#4779). MitCad turns its first angle by the right
                // hand rule about its axis: with the regions where that
                // moves them away from the normal (the reference layout)
                // the file's first angle is MitCad's second, else its
                // first. The order the regions' side tells is read and
                // tried first, the other stays a guess; where the side does
                // not tell, the file's first angle as MitCad's second
                // (mitcad#3975's order) comes first, inferred.
                let (one, two) = (
                    self.value_or(&ext.angle_one, "angle")?,
                    self.value_or(&ext.angle_two, "angle")?,
                );
                let alike = one == two
                    || matches!(
                        (
                            param(&ext.angle_one).and_then(|p| p.value),
                            param(&ext.angle_two).and_then(|p| p.value),
                        ),
                        (Some(a), Some(b)) if (a - b).abs() < 1e-12
                    );
                if alike {
                    // Both sides alike: the order does not matter.
                    extents.push((
                        json!({"type": "two_sides", "angle1": two, "angle2": one}),
                        false,
                        None,
                    ));
                    if one != two {
                        extents.push((
                            json!({"type": "two_sides", "angle1": one, "angle2": two}),
                            true,
                            None,
                        ));
                    }
                    extent_read = d.is_solid.is_some();
                } else {
                    extents.push((
                        json!({"type": "two_sides", "angle1": two, "angle2": one}),
                        false,
                        Some(true),
                    ));
                    extents.push((
                        json!({"type": "two_sides", "angle1": one, "angle2": two}),
                        true,
                        Some(false),
                    ));
                    extent_read = false;
                    side_sense = d.is_solid.is_some();
                }
            }
            Some(other) => return Err(format!("{other} is not supported")),
            None => return Err("its extent was not decoded".to_owned()),
        }
        // A full turn's regions by the stored bodies first, where the item
        // asks for it and the decoded loops select none exactly.
        let full_turn = param(&ext.angle)
            .and_then(|p| p.value)
            .is_some_and(|a| (a.abs() - std::f64::consts::TAU).abs() < 1e-9);
        let mut mapped = mapped;
        if full_turn
            && d.other.get("_profile_by_stored_bodies") == Some(&json!(true))
            && matches!(operation, "new_body" | "join" | "cut")
            && !(mapped && sets.first().is_some_and(|s| s.exact))
            && let Some((axis, _)) = axes.first()
            && let Some(set) = self.revolved_set(
                index,
                sketch,
                axis,
                sets.first(),
                operation == "cut",
                &d.other
                    .get("_own_wall_points")
                    .and_then(|v| serde_json::from_value::<Vec<[f64; 3]>>(v.clone()).ok())
                    .unwrap_or_default(),
            )
        {
            sets.insert(0, set);
            mapped = false;
        }
        // The swept angle of each extent, for volume estimates.
        let angle_of = |e: &Value| -> Option<f64> {
            let value = |v: &Value| match v {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => {
                    let name = s.trim_start_matches('-');
                    let id = self.doc.parameters().find(name)?;
                    self.doc.parameters().get(id).map(|p| p.value())
                }
                _ => None,
            };
            match e["type"].as_str()? {
                "angle" => value(&e["angle"]),
                "symmetric" => value(&e["angle"]).map(|a| 2.0 * a),
                "two_sides" => Some(value(&e["angle1"])? + value(&e["angle2"])?),
                "full" => Some(std::f64::consts::TAU),
                _ => None,
            }
        };
        let sign = match operation {
            "cut" => Some(-1.0),
            "intersect" => None,
            _ => Some(1.0),
        };
        if crate::tracing() {
            eprintln!(
                "import: item {index}: revolve read: last_sketch={last_sketch} extent_read={extent_read} solid={:?} axis={} participants={} mapped={mapped} sets={:?}",
                d.is_solid,
                d.axis.is_some(),
                operation == "new_body" || !self.participants(&d.participant_bodies).is_empty(),
                sets.iter().map(|s| (s.exact, s.guess)).collect::<Vec<_>>()
            );
        }
        let mut candidates = Vec::new();
        for (k, set) in sets.iter().enumerate() {
            for (axis, axis_guess) in &axes {
                let line = self.axis_line(axis, &info);
                // A partial one-angle turn (mitcad#4648) or two sides of
                // different angles (mitcad#4779): the file's positive (first)
                // angle turns the profile toward the sketch's normal, so the
                // regions' side of the axis tells whether MitCad's angle is
                // the file's or its negation (which side is MitCad's first).
                // That one is read and tried first, the other stays a guess.
                // An axis off the sketch plane (an edge, a face, a
                // construction axis or another sketch's line beside it) by
                // where MitCad's own axis turns the regions.
                let negate = if side_sense {
                    match line {
                        Some((a, d)) => set.negated_turn(a, d),
                        None => self.negated_turn_in_space(axis, &info, set),
                    }
                } else {
                    None
                };
                if crate::tracing() && side_sense {
                    eprintln!(
                        "import: revolve sense: axis {axis} line {line:?} \
                         regions {:?} negated {negate:?}",
                        set.parts
                    );
                }
                let mut turns: Vec<(&Value, bool, bool)> = extents
                    .iter()
                    .map(|(extent, guess, negated)| match (negate, negated) {
                        (Some(negate), Some(negated)) => {
                            (extent, *negated != negate, *negated == negate)
                        }
                        _ => (extent, *guess, false),
                    })
                    .collect();
                turns.sort_by_key(|(_, guess, _)| *guess);
                for (extent, extent_guess, sensed) in turns {
                    let extent_read = extent_read || sensed;
                    let profiles: Vec<Value> = set
                        .keys
                        .iter()
                        .map(|r| json!({"sketch": info.uid.to_string(), "region": r}))
                        .collect();
                    let mut def = json!({"type": "revolve", "profiles": profiles, "axis": axis,
                                         "extent": extent, "operation": operation});
                    if d.is_project_axis == Some(true) {
                        def["project_axis"] = json!(true);
                    }
                    let mut c = Candidate::new(def);
                    c.predicted = line
                        .zip(angle_of(extent))
                        .zip(sign)
                        .map(|(((a, d), angle), s)| s * set.turned(a, d, angle));
                    c.guess = set.guess || *axis_guess || extent_guess;
                    if last_sketch || c.guess || set.inferred {
                        c.input_provenance = InputProvenance::Inferred;
                    } else if mapped
                        && k == 0
                        && set.exact
                        && extent_read
                        && d.is_solid.is_some()
                        && d.axis.is_some()
                        && (operation == "new_body"
                            || !self.participants(&d.participant_bodies).is_empty())
                    {
                        // Profiles, axis (by the stream's own references),
                        // operation, bodies and angles are all read.
                        c.input_provenance = InputProvenance::Read;
                    }
                    // Profiles, axis and extent as decoded (mitcad#96).
                    c.first = mapped && k == 0 && !*axis_guess && !extent_guess;
                    if last_sketch {
                        c.note = Some("the sketch is the last one before it".to_owned());
                    } else if mapped && k == 0 {
                        c.note = Some("the profiles as decoded".to_owned());
                    }
                    candidates.extend(with_participants(&c, &participant_options));
                    // The file makes a body of its own of a revolution that
                    // its join finds no body for (mitcad#6709: the second
                    // tube of a part, drawn far from the first, which a
                    // later revolution joins to it), where MitCad's join
                    // refuses: the same decoded inputs, after the join.
                    if met_no_body && !c.guess {
                        candidates.extend(crate::joined_to_none(&c));
                    }
                }
            }
        }
        Ok(if surface {
            surface_candidates(candidates)
        } else {
            candidates
        })
    }

    /// An emboss (mitcad#458): MitCad's emboss of the decoded profiles on
    /// the face the file names, sunk where the file's depth is negative.
    /// Profiles moved or turned on the face (the item's horizontal and
    /// vertical distances and rotation) have no counterpart.
    fn emboss(&mut self, index: i64, d: &EmbossDetail) -> Result<Vec<Candidate>, String> {
        for (what, r) in [
            ("moved across the face", &d.horizontal_distance),
            ("moved along the face", &d.vertical_distance),
            ("turned on the face", &d.rotation_angle),
        ] {
            if param(r)
                .and_then(|p| p.value)
                .is_some_and(|v| v.abs() > 1e-12)
            {
                return Err(format!(
                    "its profiles are {what}, which MitCad's emboss has no option for"
                ));
            }
        }
        let value = param(&d.depth)
            .and_then(|p| p.value)
            .ok_or("its depth was not decoded")?;
        if value == 0.0 {
            return Err("its depth is zero".to_owned());
        }
        let sink = value < 0.0;
        let depth = match self.value_or(&d.depth, "depth")? {
            Value::String(s) if sink => json!(format!("-({s})")),
            Value::Number(n) if sink => json!(-n.as_f64().unwrap_or_default()),
            v => v,
        };
        let Some([Reference::Face(fp)]) = d.input_faces.as_deref() else {
            return Err("its face was not decoded".to_owned());
        };
        let (body, face) = self.face_input(fp).ok_or("its face was not found")?;
        let profiles = d.profile.clone().unwrap_or_default();
        let (sketch, last_sketch) = self.profile_sketch(&profiles, index)?;
        let mut sets = self.region_sets(&profiles, sketch, None, None)?;
        // The regions the decoded profile loops select first.
        let mapped = self.mapped_first(&mut sets, &d.other, sketch);
        let info = self.sketches[&sketch].clone();
        let mut candidates = Vec::new();
        for (k, set) in sets.iter().enumerate() {
            let profiles: Vec<Value> = set
                .keys
                .iter()
                .map(|r| json!({"sketch": info.uid.to_string(), "region": r}))
                .collect();
            let mut def = json!({"type": "emboss", "profiles": profiles,
                "face": {"body": body.to_string(), "face": face.to_string()}, "depth": depth});
            if sink {
                def["mode"] = json!("sink");
            }
            let mut c = Candidate::new(def);
            c.guess = set.guess;
            c.first = mapped && k == 0;
            if last_sketch || c.guess || set.inferred {
                c.input_provenance = InputProvenance::Inferred;
            } else if mapped && k == 0 && set.exact {
                // Profiles, face and depth are all read.
                c.input_provenance = InputProvenance::Read;
            }
            if last_sketch {
                c.note = Some("the sketch is the last one before it".to_owned());
            } else if mapped && k == 0 {
                c.note = Some("the profiles as decoded".to_owned());
            }
            candidates.push(c);
        }
        Ok(candidates)
    }

    /// A coil that sweeps profiles of a sketch along a helix about an axis
    /// (the `.ipt` import's coils: `profile` and `axis` in the detail),
    /// as MitCad's helix: the pitch and the turns (a height divided by the
    /// pitch), right-handed and along the axis first (against it where
    /// the detail's `flip` says so), then the other hand and direction as
    /// guesses.
    fn coil_helix(&mut self, index: i64, d: &CoilDetail) -> Result<Vec<Candidate>, String> {
        let profiles: Vec<Reference> = d
            .other
            .get("profile")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_object().map(|m| Reference::from_map(m.clone())))
            .collect();
        if profiles.is_empty() {
            return Err("its profiles were not decoded".to_owned());
        }
        let (sketch, last_sketch) = self.profile_sketch(&profiles, index)?;
        let sets = self.region_sets(&profiles, sketch, None, None)?;
        let info = self.sketches[&sketch].clone();
        let axis = d
            .other
            .get("axis")
            .and_then(Value::as_object)
            .map(|m| Reference::from_map(m.clone()));
        let axes = self.revolve_axes(&axis, &info)?;
        let operation = self.operation_here(d.operation.as_deref());
        // The bodies the file names (mitcad#235): without them all bodies
        // came first, and on a body of hundreds of faces that try alone
        // ran out of memory.
        let participant_options =
            self.participant_options(index, &d.participant_bodies, operation, info.uid);
        // A quotient of two parameters: by their names, else their values.
        let ratio = |a: &Option<Reference>, b: &Option<Reference>| -> Option<Value> {
            match (self.value(a)?, self.value(b)?) {
                (Value::String(x), Value::String(y)) => Some(json!(format!("{x} / {y}"))),
                _ => {
                    let (x, y) = (param(a)?.value?, param(b)?.value?);
                    (y != 0.0).then(|| json!(x / y))
                }
            }
        };
        let (pitch, revolutions) = match d.coil_type.as_deref() {
            Some("PitchAndRevolutionCoilType") => (
                self.value_or(&d.pitch, "pitch")?,
                self.value_or(&d.revolutions, "revolutions")?,
            ),
            Some("PitchAndHeightCoilType") => (
                self.value_or(&d.pitch, "pitch")?,
                ratio(&d.height, &d.pitch).ok_or("no height or pitch")?,
            ),
            Some("RevolutionAndHeightCoilType") => (
                ratio(&d.height, &d.revolutions).ok_or("no height or turns")?,
                self.value_or(&d.revolutions, "revolutions")?,
            ),
            other => return Err(format!("coil type {other:?} is not supported")),
        };
        // A taper (mitcad#235): the coil on a cone of that half angle, the
        // profiles moving out (or in) by the pitch times its tangent for
        // every pitch they rise; which way is not decoded, out first.
        let growths: Vec<Option<Value>> = if Self::is_zero(&d.angle) {
            vec![None]
        } else {
            let angle = self.value_or(&d.angle, "taper")?;
            let tangent = param(&d.angle).and_then(|p| p.value).map(f64::tan);
            [1.0, -1.0]
                .into_iter()
                .map(|sign: f64| match (&pitch, &angle) {
                    (Value::String(p), Value::String(a)) => Some(json!(format!(
                        "{}{p} * tan({a})",
                        if sign < 0.0 { "-" } else { "" }
                    ))),
                    _ => Some(json!(sign * pitch.as_f64()? * tangent?)),
                })
                .collect()
        };
        if growths.iter().any(Option::is_none) && growths.len() > 1 {
            return Err("the taper's growth could not be given".to_owned());
        }
        // Flat ends (mitcad#235): their transition and flat angles. MitCad's
        // turns are those at the full pitch; the file's may count the ends
        // too (not decoded): as given first, then less the ends' angles.
        let end_of = |key: &str| -> Option<Value> {
            let e = d.other.get(key)?.as_object()?;
            let r = |k: &str| {
                e.get(k)
                    .and_then(Value::as_object)
                    .map(|m| Reference::from_map(m.clone()))
            };
            Some(
                json!({"transition_angle": self.value(&r("transition"))?, "flat_angle": self.value(&r("flat"))?}),
            )
        };
        let (start_end, end_end) = (end_of("startEnd"), end_of("endEnd"));
        let mut turn_options = vec![revolutions.clone()];
        if start_end.is_some() || end_end.is_some() {
            let angles: f64 = ["startEnd", "endEnd"]
                .iter()
                .filter_map(|k| d.other.get(*k))
                .flat_map(|e| ["transition", "flat"].map(|k| e[k]["value"].as_f64()))
                .map(|v| v.unwrap_or(0.0))
                .sum();
            let given = match &revolutions {
                Value::String(_) => None,
                v => v.as_f64(),
            }
            .or_else(|| {
                (d.coil_type.as_deref() == Some("PitchAndRevolutionCoilType"))
                    .then(|| param(&d.revolutions).and_then(|p| p.value))
                    .flatten()
            });
            if let Some(n) = given {
                let fewer = n - angles / std::f64::consts::TAU;
                if fewer > 0.0 {
                    turn_options.push(json!(fewer));
                }
            }
        }
        // The direction along the axis the decoder read (`flip`) first.
        let reversed = d.other.get("flip").and_then(Value::as_bool) == Some(true);
        let mut candidates = Vec::new();
        for set in &sets {
            for (axis, axis_guess) in &axes {
                for (g, growth) in growths.iter().enumerate() {
                    for (n, turns) in turn_options.iter().enumerate() {
                        for (k, (left_handed, flip)) in [
                            (false, reversed),
                            (true, reversed),
                            (false, !reversed),
                            (true, !reversed),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let profiles: Vec<Value> = set
                                .keys
                                .iter()
                                .map(|r| json!({"sketch": info.uid.to_string(), "region": r}))
                                .collect();
                            let mut def = json!({"type": "helix", "profiles": profiles, "axis": axis,
                        "pitch": pitch, "revolutions": turns,
                        "left_handed": left_handed, "flip": flip, "operation": operation});
                            if let Some(growth) = growth {
                                def["growth"] = growth.clone();
                                def["construction"] = json!("mitcad");
                            }
                            if let Some(e) = &start_end {
                                def["start"] = e.clone();
                            }
                            if let Some(e) = &end_end {
                                def["end"] = e.clone();
                            }
                            let mut c = Candidate::new(def);
                            c.guess = set.guess || *axis_guess || k > 0 || g > 0 || n > 0;
                            if last_sketch || c.guess || set.inferred {
                                c.input_provenance = InputProvenance::Inferred;
                            }
                            if last_sketch {
                                c.note = Some("the sketch is the last one before it".to_owned());
                            }
                            candidates.extend(with_participants(&c, &participant_options));
                        }
                    }
                }
            }
        }
        // The coil as decoded once more, right after it, with the seams of
        // the helix's pieces shifted (mitcad#235): OCCT's cut or join can
        // fail or leave part of the coil uncut where those seams meet the
        // seams of the body's faces about the axis. A coil that gives the
        // file's state as built first never gets to it. (Only the decoded
        // definitions, not the guesses, so that the guesses keep their
        // places among the candidates tried; the retry itself is a guess,
        // tried after the others where guesses come last.)
        let mut with_shifted = Vec::with_capacity(candidates.len());
        for c in candidates {
            let shifted = (!c.guess).then(|| {
                let mut s = c.clone();
                s.guess = true;
                s.input_provenance = InputProvenance::Inferred;
                for def in s.defs.iter_mut().filter(|d| d["type"] == "helix") {
                    def["piece_shift"] = json!(COIL_PIECE_SHIFT);
                }
                let shift = "the seams of the helix's pieces shifted by a sixth of a turn";
                s.note = Some(match s.note.take() {
                    Some(n) => format!("{n}; {shift}"),
                    None => shift.to_owned(),
                });
                s
            });
            with_shifted.push(c);
            with_shifted.extend(shifted);
        }
        Ok(with_shifted)
    }

    /// A revolve axis as a line of the sketch plane (a point and a unit
    /// direction, sketch mm): a sketch line, or an origin axis that lies
    /// in the plane.
    fn axis_line(&self, axis: &Value, sketch: &SketchInfo) -> Option<([f64; 2], [f64; 2])> {
        let output = self.doc.sketch_output(sketch.uid)?;
        let frame = output.frame;
        let unit2 = |d: [f64; 2]| {
            let n = d[0].hypot(d[1]);
            (n > 1e-12).then(|| [d[0] / n, d[1] / n])
        };
        match axis {
            Value::String(o) => {
                let dir = match o.as_str() {
                    "x" => [1.0, 0.0, 0.0],
                    "y" => [0.0, 1.0, 0.0],
                    "z" => [0.0, 0.0, 1.0],
                    _ => return None,
                };
                let normal = geom::normal(&frame);
                let in_plane = geom::dot(dir, normal).abs() < 1e-9
                    && geom::dot(geom::sub([0.0; 3], frame.origin), normal).abs() < 1e-6;
                if !in_plane {
                    return None;
                }
                let a = geom::to_sketch(&frame, [0.0; 3]);
                let d = unit2([geom::dot(dir, frame.x_axis), geom::dot(dir, frame.y_axis)])?;
                Some((a, d))
            }
            Value::Object(m) => {
                let curve = m.get("curve")?.as_str()?.strip_prefix('c')?.parse().ok()?;
                // A line of another sketch (mitcad#96): where it lies in
                // this sketch's plane.
                let own = sketch.uid.to_string();
                let other = match m.get("sketch").and_then(Value::as_str) {
                    Some(uid) if uid != own => Some(self.doc.sketch_output(uid.parse().ok()?)?),
                    _ => None,
                };
                let of = other.as_ref().unwrap_or(&output);
                let (a, b) = match of.solved.curves.get(&mitcad_model::EntityUid(curve))? {
                    mitcad_model::sketch::geometry::Curve2::Line { a, b } => (*a, *b),
                    _ => return None,
                };
                let (a, b) = match &other {
                    Some(o) => {
                        let (p, q) = (o.frame.point(a), o.frame.point(b));
                        let normal = geom::normal(&frame);
                        let off = |x| geom::dot(geom::sub(x, frame.origin), normal).abs();
                        if off(p) > 1e-6 || off(q) > 1e-6 {
                            return None;
                        }
                        (geom::to_sketch(&frame, p), geom::to_sketch(&frame, q))
                    }
                    None => (a, b),
                };
                Some((a, unit2([b[0] - a[0], b[1] - a[1]])?))
            }
            _ => None,
        }
    }

    /// [`RegionSet::negated_turn`] for an axis that is no line of the
    /// sketch plane (mitcad#4779): a body's edge or face, a construction
    /// axis or another sketch's line, wherever it lies. The axis as MitCad
    /// resolves it (its origin and direction, which the right hand rule of
    /// MitCad's angle goes by); None where it does not resolve.
    fn negated_turn_in_space(
        &self,
        axis: &Value,
        sketch: &SketchInfo,
        set: &RegionSet,
    ) -> Option<bool> {
        let frame = self.doc.sketch_output(sketch.uid)?.frame;
        let reference = mitcad_model::GeomRef::from_value(axis.clone()).ok()?;
        let line = self.doc.resolve_axis(&reference).ok()?;
        set.negated_turn_about(&frame, line.origin, line.direction)
    }

    /// The revolve axis: an origin or construction axis, a sketch line or
    /// an edge; without one decoded, the sketch's lines (centre lines
    /// first) and the origin axes, all guesses.
    fn revolve_axes(
        &self,
        axis: &Option<Reference>,
        sketch: &SketchInfo,
    ) -> Result<Vec<(Value, bool)>, String> {
        match axis {
            Some(Reference::ConstructionAxis(c)) => {
                if let Some(o) = c.origin.clone().flatten() {
                    return match o.as_str() {
                        "X" | "Y" | "Z" => Ok(vec![(json!(o.to_lowercase()), false)]),
                        other => Err(format!("axis {other}")),
                    };
                }
                // An axis off the timeline by its geometry (an `.ipt`
                // part's work axis, as its planes take them): fixed where
                // it is, then the guesses.
                if c.timeline_index.flatten().is_none()
                    && let Some((o, v)) = c
                        .geometry
                        .as_ref()
                        .and_then(|g| Some((mm3(g.origin?), geom::unit(g.direction?)?)))
                {
                    let fixed = json!({"origin": o, "direction": v});
                    let mut axes = vec![(fixed, false)];
                    axes.extend(self.revolve_axes(&None, sketch)?);
                    return Ok(axes);
                }
                let uid = c
                    .timeline_index
                    .flatten()
                    .and_then(|i| self.features.get(&i))
                    .ok_or("its construction axis was not imported")?;
                Ok(vec![(json!(uid.to_string()), false)])
            }
            Some(Reference::SketchEntity(e)) => {
                let s = e
                    .sketch_timeline_index
                    .flatten()
                    .and_then(|i| self.sketches.get(&i));
                let s = s.ok_or("the axis' sketch was not imported")?;
                let id = e.id.clone().flatten().ok_or("the axis line has no id")?;
                let curve = s.ids.get(&id).ok_or("the axis line was left out")?;
                // Read from the axis input's curve ids (mitcad#96): the
                // guesses stay after it.
                let decoded = json!({"sketch": s.uid.to_string(), "curve": curve});
                let mut axes = vec![(decoded.clone(), false)];
                axes.extend(
                    self.revolve_axes(&None, sketch)?
                        .into_iter()
                        .filter(|(a, _)| *a != decoded),
                );
                Ok(axes)
            }
            // A cylindrical or conical face (the API reference dumps' six
            // revolutions about a face): its axis where the face was found,
            // fixed there, the guesses after it.
            Some(Reference::Face(fp)) => {
                let (o, v) = fp
                    .geometry
                    .as_ref()
                    .filter(|g| matches!(g.geometry_type.as_deref(), Some("Cylinder" | "Cone")))
                    .and_then(|g| Some((mm3(g.origin?), geom::unit(g.axis?)?)))
                    .ok_or("the axis face was not found or is not round")?;
                let fixed = json!({"origin": o, "direction": v});
                let mut axes = vec![(fixed, false)];
                axes.extend(self.revolve_axes(&None, sketch)?);
                Ok(axes)
            }
            Some(Reference::Edge(fp)) => {
                let (body, edge) =
                    refs::resolve_edge(self.doc, fp).ok_or("the axis edge was not found")?;
                Ok(vec![(
                    json!({"body": body.to_string(), "edge": edge.to_string()}),
                    false,
                )])
            }
            Some(_) => Err("the axis is not supported".to_owned()),
            None => {
                let mut axes = Vec::new();
                if let Some(def) = self.doc.feature(sketch.uid)
                    && let mitcad_model::FeatureDef::Sketch(s) = &def.def
                {
                    let lines: Vec<_> = s
                        .entities
                        .iter()
                        .filter(|e| matches!(e.kind, mitcad_model::sketch::EntityKind::Line { .. }))
                        .collect();
                    let centre = |e: &&mitcad_model::sketch::Entity| match e.kind {
                        mitcad_model::sketch::EntityKind::Line { centerline, .. } => !centerline,
                        _ => true,
                    };
                    let mut lines = lines;
                    lines.sort_by_key(centre);
                    for e in lines.iter().take(12) {
                        axes.push((json!({"sketch": sketch.uid.to_string(), "curve": format!("c{}", e.id.0)}), true));
                    }
                }
                for a in ["x", "y", "z"] {
                    axes.push((json!(a), true));
                }
                Ok(axes)
            }
        }
    }

    // Fillets and chamfers.

    pub fn fillet(&mut self, d: &FilletDetail) -> Result<Vec<Candidate>, String> {
        let sets = d.edge_sets.clone().unwrap_or_default();
        if sets.is_empty() {
            return Err("no edge sets decoded".to_owned());
        }
        let curvature = |s: &EdgeSet| {
            d.is_g2 == Some(true)
                || s.continuity
                    .as_deref()
                    .is_some_and(|c| c.starts_with("Curvature"))
        };
        let value = |r: &Option<Reference>| param(r).and_then(|p| p.value).map(mm);
        // Per set: its size, the options next to it, and the cross section
        // the history's edges are matched with (a variable one by its mean
        // radius, an asymmetric one by its contact distances).
        let mut sizes = Vec::new();
        let mut options = Vec::new();
        // Per set: the curvature continuity an asymmetric set's flag asks
        // for, kept for a later reading only (mitcad#3922).
        let mut conic_g2: Vec<Option<serde_json::Map<String, Value>>> = Vec::new();
        let mut sections: Vec<Vec<Section>> = Vec::new();
        for s in &sets {
            let mut extra = serde_json::Map::new();
            let mut g2 = None;
            let size = match s.edge_set_type.as_deref() {
                Some("ChordLengthFilletEdgeSet") => {
                    sections.push(vec![Section::Fillet(value(&s.radius).unwrap_or(1.0))]);
                    json!({"type": "chord_length", "length": self.value_or(&s.other_ref("chordLength"), "chord length")?})
                }
                Some("VariableRadiusFilletEdgeSet") => {
                    let mut size = json!({"type": "variable",
                        "start": self.value_or(&s.start_radius, "start radius")?,
                        "end": self.value_or(&s.end_radius, "end radius")?});
                    if let Some(vertex) = self.variable_start_vertex(s, d) {
                        size["start_vertex"] = json!(vertex);
                    }
                    let radii = s.mid_radii.clone().unwrap_or_default();
                    // Positions as parameters, or as plain numbers.
                    let positions: Vec<Option<f64>> = match &s.mid_positions {
                        Some(refs) => refs
                            .iter()
                            .map(|r| r.parameter().and_then(|p| p.value))
                            .collect(),
                        None => s
                            .other
                            .get("midPositions")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().map(Value::as_f64).collect())
                            .unwrap_or_default(),
                    };
                    if radii.len() != positions.len() {
                        return Err("the mid radii and their positions do not pair up".to_owned());
                    }
                    let mut mid = Vec::new();
                    let mut all = vec![value(&s.start_radius), value(&s.end_radius)];
                    for (radius, position) in radii.iter().zip(&positions) {
                        let radius = Some(radius.clone());
                        let position = position.ok_or("a mid radius position was not decoded")?;
                        mid.push(json!({"position": position,
                            "radius": self.value_or(&radius, "mid radius")?}));
                        all.push(value(&radius));
                    }
                    let known: Vec<f64> = all.into_iter().flatten().collect();
                    let mean = match known.as_slice() {
                        [] => value(&s.radius).unwrap_or(1.0),
                        known => known.iter().sum::<f64>() / known.len() as f64,
                    };
                    if !mid.is_empty() {
                        size["mid"] = Value::Array(mid);
                    }
                    // The stored rounding's radius runs through the radii
                    // as their natural cubic spline by arc length, straight
                    // without mid radii (mitcad#3687: within 2 µm of the
                    // stored edges).
                    // A file that says its radius is level at both ends
                    // (`radiusLaw`, the `.sldprt` reader's, mitcad#6526)
                    // takes MitCad's own law.
                    if s.other.get("radiusLaw").and_then(Value::as_str) != Some("level") {
                        size["law"] = json!("natural");
                    }
                    sections.push(vec![Section::Fillet(mean)]);
                    size
                }
                Some(t) if t.contains("Asymmetric") => {
                    let (a, b) = (
                        value(&s.offset_one).unwrap_or(0.1),
                        value(&s.offset_two).unwrap_or(0.1),
                    );
                    sections.push(vec![Section::Chamfer(a, b), Section::Chamfer(b, a)]);
                    json!({"type": "asymmetric",
                        "distance1": self.value_or(&s.offset_one, "first offset")?,
                        "distance2": self.value_or(&s.offset_two, "second offset")?,
                        "flip": s.is_flipped == Some(true)})
                }
                // A full round (mitcad#4375): MitCad's Full Round set
                // (mitcad#2279) on the two side edges of the face it takes
                // away; the geometry kernel works out its radius.
                Some(mitcad_f3d_design::inputs::FULL_ROUND) => {
                    sections.push(vec![Section::Fillet(1.0)]);
                    json!({"type": "full_round"})
                }
                Some(t) if !t.starts_with("ConstantRadius") => {
                    return Err(format!("{t} is not supported"));
                }
                _ => {
                    sections.push(vec![Section::Fillet(value(&s.radius).unwrap_or(1.0))]);
                    json!({"type": "constant", "radius": self.value_or(&s.radius, "radius")?})
                }
            };
            if curvature(s) {
                let mut continuity = serde_json::Map::new();
                continuity.insert("continuity".to_owned(), json!("curvature"));
                if s.tangency_weight.is_some() {
                    continuity.insert(
                        "tangency_weight".to_owned(),
                        self.value_or(&s.tangency_weight, "tangency weight")?,
                    );
                }
                // An asymmetric set's rounding is the conic tangent to both
                // faces, whatever its continuity flag says (mitcad#3922:
                // the file's flag says curvature continuous with weight 1,
                // its stored rounding is the elliptic arc, within 2 µm and
                // with the volume it takes away, which no curvature
                // continuous section has): the conic first, the flag's
                // reading after it as a guess.
                if size["type"] == "asymmetric" {
                    g2 = Some(continuity);
                } else {
                    extra.extend(continuity);
                    // The stored rounding's cross-section is two quartic
                    // spans (mitcad#3878: its poles to 1e-15 at weights 1
                    // and 2); an asymmetric set's flag reading above keeps
                    // the quintic, its stored surface is another blend.
                    extra.insert("section".to_owned(), json!("two_span"));
                }
            } else if weighted_tangent(s)
                && matches!(size["type"].as_str(), Some("constant" | "chord_length"))
            {
                // A tangent set's tangency weight other than 1 shapes its
                // rounding (mitcad#4862: the stored blends of such a set
                // are the conic through the rolling ball's contact points
                // whose middle weight is the weight times the circular
                // arc's, in each section across the edge).
                extra.insert(
                    "tangency_weight".to_owned(),
                    self.value_or(&s.tangency_weight, "tangency weight")?,
                );
            }
            sizes.push(size);
            options.push(extra);
            conic_g2.push(g2);
        }
        let rolling = d.is_rolling_ball_corner != Some(false);
        let tangent = |s: &EdgeSet| s.is_tangent_chain.or(d.is_tangent_chain) != Some(false);
        let make = |body: &str, edges: &[SetEdges]| -> Value {
            let sets: Vec<Value> = edges
                .iter()
                .filter(|(_, e)| !e.is_empty())
                .map(|(i, e)| {
                    let mut set =
                        json!({"edges": e, "size": sizes[*i], "tangent_chain": tangent(&sets[*i])});
                    for (key, value) in &options[*i] {
                        set[key] = value.clone();
                    }
                    set
                })
                .collect();
            // (Two roundings wider than a strip: the stored bodies' section,
            // the later on the earlier one's contact line, mitcad#5622.)
            json!({"type": "fillet", "body": body, "sets": sets, "rolling_ball_corners": rolling,
                "narrow_face_ride": "contact_line"})
        };
        let inputs_read = read_constant_fillet_inputs(d)
            || read_variable_fillet_inputs(d, &sizes)
            || read_asymmetric_fillet_inputs(d)
            || read_full_round_fillet_inputs(d);
        let mut candidates = self.dressup(&sets, &sections, &make, inputs_read)?;
        // Asymmetric: the first offset on the face on the left of the file
        // edge's direction unless the set's flag (`decoded_sides`,
        // mitcad#3922); the other reading next to each definition (as for
        // chamfers), for edges whose direction is not known.
        if sizes.iter().any(|s| s["type"] == "asymmetric") {
            candidates = candidates
                .into_iter()
                .flat_map(|c| {
                    let mut flipped = c.clone();
                    for def in &mut flipped.defs {
                        for set in def["sets"].as_array_mut().into_iter().flatten() {
                            if set["size"]["type"] == "asymmetric" {
                                let f = set["size"]["flip"].as_bool().unwrap_or(false);
                                set["size"]["flip"] = json!(!f);
                            }
                        }
                    }
                    flipped.guess = true;
                    flipped.input_provenance = InputProvenance::Inferred;
                    [c, flipped]
                })
                .collect();
        }
        // The asymmetric sets as their continuity flag reads, after all
        // the conic ones (a set found by its sizes' parameters).
        if conic_g2.iter().any(Option::is_some) {
            let flagged: Vec<Candidate> = candidates
                .iter()
                .map(|c| {
                    let mut g2 = c.clone();
                    for def in &mut g2.defs {
                        for set in def["sets"].as_array_mut().into_iter().flatten() {
                            let of = sizes.iter().position(|s| {
                                s["type"] == "asymmetric"
                                    && s["distance1"] == set["size"]["distance1"]
                                    && s["distance2"] == set["size"]["distance2"]
                            });
                            if let Some(Some(continuity)) = of.map(|i| &conic_g2[i]) {
                                for (key, value) in continuity {
                                    set[key] = value.clone();
                                }
                            }
                        }
                    }
                    g2.guess = true;
                    g2.input_provenance = InputProvenance::Inferred;
                    g2
                })
                .collect();
            candidates.extend(flagged);
        }
        Ok(candidates)
    }

    /// The vertex a variable set's radius starts at (mitcad#3687): the
    /// file's start radius sits at the start of the set's edge, so for a
    /// set of one edge without a tangent chain, the vertex of the edge's
    /// body at the edge's start point. None where the set is a chain or
    /// the vertex is not found (the kernel's start of the chain then).
    fn variable_start_vertex(&self, s: &EdgeSet, d: &FilletDetail) -> Option<String> {
        if s.is_tangent_chain.or(d.is_tangent_chain) != Some(false) {
            return None;
        }
        let [Reference::Edge(edge)] = s.edges.as_deref()? else {
            return None;
        };
        let vertex = Fingerprint {
            object_type: Some("BRepVertex".to_owned()),
            point: Some(edge.start_point.flatten()?),
            body: edge.body.clone(),
            component: edge.component.clone(),
            occurrence: edge.occurrence.clone(),
            f3d: edge.f3d.clone(),
            ..Fingerprint::default()
        };
        let (edge_body, _) = refs::resolve_edge(self.doc, edge)?;
        let (body, name) = refs::resolve_vertex(self.doc, &vertex)?;
        (body == edge_body).then(|| name.to_string())
    }

    pub fn chamfer(&mut self, d: &ChamferDetail) -> Result<Vec<Candidate>, String> {
        let mut sets = d.edge_sets.clone().unwrap_or_default();
        if sets.is_empty() && d.edges.is_some() {
            // Retired form: one set of `edges`.
            sets.push(EdgeSet {
                edges: d.edges.clone(),
                ..EdgeSet::default()
            });
        }
        if sets.is_empty() {
            return Err("no edge sets decoded".to_owned());
        }
        let corner = match d.corner_type.as_deref() {
            None => "chamfer",
            Some(c) if c.starts_with("Chamfer") => "chamfer",
            Some(c) if c.starts_with("Miter") => "miter",
            Some(c) if c.starts_with("Blend") => "blend",
            Some(c) => return Err(format!("chamfer corners of type {c} are not supported")),
        };
        let legacy = d.chamfer_type.as_deref().unwrap_or("");
        let mut sizes = Vec::new();
        let mut sections = Vec::new();
        for s in &sets {
            let kind = s.edge_set_type.as_deref().unwrap_or(legacy);
            // The cross section, either way round where it is not decoded.
            let length = |r: &Option<Reference>| mm(param(r).and_then(|p| p.value).unwrap_or(0.1));
            let (size, section) = if kind.contains("TwoDistances") || s.distance_one.is_some() {
                let d1 = self.value_or(&s.distance_one, "first distance")?;
                let d2 = self.value_or(&s.distance_two, "second distance")?;
                let (a, b) = (length(&s.distance_one), length(&s.distance_two));
                (
                    json!({"type": "two_distances", "distance1": d1, "distance2": d2}),
                    vec![Section::Chamfer(a, b), Section::Chamfer(b, a)],
                )
            } else if kind.contains("DistanceAndAngle") || s.angle.is_some() {
                let dist = self.value_or(&s.distance, "distance")?;
                let a = length(&s.distance);
                let angle = param(&s.angle)
                    .and_then(|p| p.value)
                    .unwrap_or(std::f64::consts::FRAC_PI_4);
                (
                    json!({"type": "distance_angle", "distance": dist,
                        "angle": self.value_or(&s.angle, "angle")?}),
                    vec![
                        Section::ChamferAngle(a, angle, false),
                        Section::ChamferAngle(a, angle, true),
                    ],
                )
            } else {
                let dist = self.value_or(&s.distance, "distance")?;
                let a = length(&s.distance);
                (
                    json!({"type": "equal_distance", "distance": dist}),
                    vec![Section::Chamfer(a, a)],
                )
            };
            sizes.push((
                size,
                s.is_flipped == Some(true),
                s.is_tangent_chain != Some(false),
            ));
            sections.push(section);
        }
        let make = |body: &str, edges: &[SetEdges]| -> Value {
            let sets: Vec<Value> = edges
                .iter()
                .filter(|(_, e)| !e.is_empty())
                .map(|(i, e)| {
                    let (size, flip, tangent) = &sizes[*i];
                    json!({"edges": e, "size": size, "flip": flip, "tangent_chain": tangent})
                })
                .collect();
            json!({"type": "chamfer", "body": body, "sets": sets, "corner": corner})
        };
        let mut candidates = self.dressup(&sets, &sections, &make, read_chamfer_inputs(d))?;
        // Two distances: which face takes which is not decoded. Each
        // definition with the other reading next to it: the wrong one can
        // come within the tolerance, and the right one is tried before
        // other edges. So too a distance and angle whose face is not
        // decoded (no `isFlipped`, as in the `.ipt` import): the distance
        // on either face of the edge.
        let undecided = |(i, (s, _, _)): (usize, &(Value, bool, bool))| {
            s["type"] == "two_distances"
                || (s["type"] == "distance_angle" && sets[i].is_flipped.is_none())
        };
        if sizes.iter().enumerate().any(undecided) {
            candidates = candidates
                .into_iter()
                .flat_map(|c| {
                    let mut flipped = c.clone();
                    for def in &mut flipped.defs {
                        for set in def["sets"].as_array_mut().into_iter().flatten() {
                            let f = set["flip"].as_bool().unwrap_or(false);
                            set["flip"] = json!(!f);
                        }
                    }
                    flipped.guess = true;
                    flipped.input_provenance = InputProvenance::Inferred;
                    [c, flipped]
                })
                .collect();
        }
        Ok(candidates)
    }

    /// Fillet or chamfer candidates: edges from the fingerprints (external
    /// dumps), else the edges the history's next states no longer have;
    /// with [`Importer::guesses`] set, the next part of them (the edges
    /// found by their names, then one state's guesses at a time).
    fn dressup(
        &mut self,
        sets: &[EdgeSet],
        sections: &[Vec<Section>],
        make: &dyn Fn(&str, &[SetEdges]) -> Value,
        inputs_read: bool,
    ) -> Result<Vec<Candidate>, String> {
        let mut lazy = self.guesses.take();
        let result = self.dressup_part(sets, sections, make, inputs_read, lazy.as_mut());
        self.guesses = lazy;
        result
    }

    /// [`Importer::dressup`]: all candidates, or with `lazy` the next part.
    fn dressup_part(
        &mut self,
        sets: &[EdgeSet],
        sections: &[Vec<Section>],
        make: &dyn Fn(&str, &[SetEdges]) -> Value,
        inputs_read: bool,
        mut lazy: Option<&mut Guesses>,
    ) -> Result<Vec<Candidate>, String> {
        if lazy.as_ref().is_some_and(|g| g.done) {
            return Ok(Vec::new());
        }
        let named_first = lazy.as_ref().is_none_or(|g| !g.named);
        if let Some(g) = lazy.as_deref_mut() {
            g.named = true;
        }
        let fingerprints: Vec<Vec<&Fingerprint>> = sets
            .iter()
            .map(|s| {
                s.edges
                    .iter()
                    .flatten()
                    .filter_map(|r| match r {
                        Reference::Edge(fp) => Some(&**fp),
                        // A face the decoder did not turn into its edges
                        // (mitcad#96): not found.
                        Reference::Face(fp) if fp.f3d.is_some() => Some(&**fp),
                        _ => None,
                    })
                    .collect()
            })
            .collect();
        // Edges the stream decoder found by their names (`_f3d`) come first,
        // then what the history suggests; an external dump's edges are
        // taken as they are.
        let mut first = Vec::new();
        let mut named_error = None;
        if named_first && fingerprints.iter().any(|f| !f.is_empty()) {
            let named = fingerprints.iter().flatten().any(|fp| fp.f3d.is_some());
            let result = self.dressup_by_fingerprints(&fingerprints, sections, make, inputs_read);
            if !named && let Some(g) = lazy.as_deref_mut() {
                g.done = true;
            }
            match result {
                Ok((c, _)) if !named => return Ok(vec![c]),
                Err(e) if !named => return Err(e),
                Ok((mut c, twins)) => {
                    c.note = Some(BY_NAME.to_owned());
                    let mut chains = self.by_chains(&c);
                    // Adjust patterns rebuild the seed operations at each
                    // placement. Independent chains that match the stored
                    // seed also let each placement rebuild them separately.
                    // Chains that round one face full from both its sides
                    // (a fin's top, mitcad#5400) are one rounding: built
                    // one after the other, the second's ball no longer
                    // meets the first's where the full round ends against
                    // the faces beyond, so the whole definition comes first
                    // there and the chains after it.
                    let full_round = chains
                        .as_ref()
                        .is_some_and(|c| chains_round_a_face_full(&c.defs));
                    let chains_first =
                        chains.is_some() && self.used_by_adjust_pattern() && !full_round;
                    // Which of the two comes first, and why (mitcad#5400:
                    // a trace showed only the chains, and nothing told
                    // whether the whole definition was offered at all).
                    if crate::tracing()
                        && let Some(order) =
                            dressup_chain_order(chains.is_some(), full_round, chains_first)
                    {
                        eprintln!(
                            "import: edges by their names: {}",
                            match order {
                                ChainOrder::ChainsFirst => {
                                    "its tangent chains one at a time first, the whole \
                                     definition after them (an adjust pattern repeats the item)"
                                }
                                ChainOrder::WholeFirstFullRound => {
                                    "the whole definition first, its tangent chains one at a \
                                     time after it (two chains round one face full from both \
                                     its sides)"
                                }
                                ChainOrder::WholeFirst => {
                                    "the whole definition first, its tangent chains one at a \
                                     time after it"
                                }
                            }
                        );
                    }
                    if chains_first {
                        first.extend(chains.take());
                    }
                    first.push(c);
                    first.extend(chains);
                    // With the other edges of the sliver faces beside them
                    // (mitcad#224), after the edges alone.
                    if let Some(mut t) = twins {
                        t.note = Some(format!(
                            "{BY_NAME}, with the other edges of the slivers beside them"
                        ));
                        first.push(t);
                    }
                }
                Err(e) => {
                    if crate::tracing() {
                        eprintln!("import: edges by their names: {e}");
                    }
                    // (A suppressed item's placeholder says it, mitcad#180.)
                    self.suppressed.named_error = Some(e.clone());
                    named_error = Some(e);
                    // The components of their bodies, for a suppressed
                    // item's retry with the closed runs (mitcad#4929).
                    let own = self.component;
                    let components = &self.components;
                    let on: Vec<Option<ComponentUid>> = fingerprints
                        .iter()
                        .flatten()
                        .filter_map(|fp| fp.f3d.as_ref())
                        .map(|f| f.component.map_or(Some(own), |c| components.of_object(c)))
                        .collect();
                    self.suppressed.named_edges_on(on);
                    // Edges the file names that its history no longer has
                    // are no input of the file's operation: the other edges
                    // come first (the history checks them).
                    if let Some((subset, lost)) = without_stale_edges(&fingerprints)
                        .or_else(|| without_earlier_edge(&fingerprints))
                        && let Ok((mut c, _)) =
                            self.dressup_by_fingerprints(&subset, sections, make, false)
                    {
                        // One whole message for one edge and for several,
                        // the count a plural template's (mitcad#3005).
                        let plural_count = lost;
                        c.note = Some(if lost == 1 {
                            format!("{BY_NAME}; 1 edge the file no longer has left out")
                        } else {
                            format!(
                                "{BY_NAME}; {plural_count} edges the file no longer has left out"
                            )
                        });
                        c.input_provenance = InputProvenance::Inferred;
                        // A pattern's copies may have an edge the body lacks
                        // here (mitcad#3375).
                        self.keep_lost_edges(&mut c, &fingerprints, &subset);
                        let chains = self.by_chains(&c);
                        // The lost references in their place as the edges
                        // that join the others end to end along a face all
                        // of them share (mitcad#343).
                        let joined = self.with_joining_edges(&c, lost).map(|mut j| {
                            j.note = Some(if lost == 1 {
                                format!(
                                    "{BY_NAME}; 1 edge the file no longer has taken as the edges \
                                     joining the others along their common face"
                                )
                            } else {
                                format!(
                                    "{BY_NAME}; {plural_count} edges the file no longer has taken \
                                     as the edges joining the others along their common face"
                                )
                            });
                            j
                        });
                        first.push(c);
                        first.extend(chains);
                        first.extend(joined);
                    }
                }
            }
        }
        if !self.oracle.enabled {
            if let Some(g) = lazy.as_deref_mut() {
                g.done = true;
            }
            if !first.is_empty() {
                return Ok(first);
            }
            return Err(match named_error {
                Some(e) => format!("{e} (no history to find them)"),
                None => "its edges were not decoded (no history to find them)".to_owned(),
            });
        }
        // (The edges found by their names are not tried twice.)
        let mut seen: BTreeSet<Vec<String>> = first.iter().map(|c| dressup_key(&c.defs)).collect();
        // One part at a time: the edges found by their names before the
        // states' guesses.
        let mut skip = 0;
        if let Some(g) = lazy.as_deref_mut() {
            if !first.is_empty() {
                g.seen = seen;
                g.given = true;
                return Ok(first);
            }
            seen = std::mem::take(&mut g.seen);
            skip = g.states;
        }
        // The edges the next states lost. (Bodies kept within the tolerance
        // as their stored ones, mitcad#285.)
        let stored = self.stored_counterparts();
        let kernel = self.doc.kernel();
        let bodies: Vec<(BodyUid, K::Shape, Option<Sig>)> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| {
                let sig = stored.get(&b.uid).copied();
                (
                    b.uid,
                    b.shape.clone(),
                    sig.or_else(|| Sig::of(kernel, b.shape)),
                )
            })
            .collect();
        // The file's state before the item, which the replay matches
        // (mitcad#440): an edge as far off it as off the next state was not
        // taken away by the item.
        let before_state: Vec<(StoredBody<K::Shape>, Sig)> = match self.oracle.cursor {
            Some(c) => self
                .oracle
                .state(kernel, c)
                .map(|s| s.to_vec())
                .unwrap_or_default(),
            None => Vec::new(),
        };
        // The least depth of the item's dressups at an edge of a wedge.
        let least_depth = |wedge: f64| {
            sections
                .iter()
                .flatten()
                .map(|s| s.depth(wedge))
                .fold(f64::INFINITY, f64::min)
        };
        let mut candidates = Vec::new();
        let mut last_error = None;
        // (Past the item's own state too: below, a later state is looked
        // at only while the item's own lost no edges.)
        let from = self.oracle.next_index();
        let states = from..self.oracle.count().min(from + 4);
        let count = states.len();
        for q in states.skip(skip) {
            // One state's guesses at a time: the next ones when these give
            // no state.
            if let Some(g) = lazy.as_deref_mut() {
                if !candidates.is_empty() {
                    break;
                }
                // Past the item's own state, once that lost edges: a later
                // state's guesses add only edges the item's state did not
                // lose, or the same ones again (mitcad#181; seconds a state
                // on large bodies).
                if g.own_gone && g.own.is_some_and(|own| q > own) {
                    if crate::tracing() {
                        eprintln!(
                            "import: state {q}: not looked at, the item's own state lost its edges"
                        );
                    }
                    g.states = count;
                    break;
                }
                g.states += 1;
            }
            let kernel = self.doc.kernel();
            let state: Vec<(StoredBody<K::Shape>, Sig)> = match self.oracle.state(kernel, q) {
                Ok(s) => s.to_vec(),
                Err(e) => {
                    last_error = Some(e);
                    continue;
                }
            };
            // Only bodies the state changed: the replay's without an equal
            // in the state, against the state's without one in the replay.
            let mut used = vec![false; state.len()];
            let mut changed = Vec::new();
            for (uid, shape, sig) in &bodies {
                let same =
                    sig.and_then(|s| (0..state.len()).find(|&j| !used[j] && state[j].1.same(&s)));
                match same {
                    Some(j) => used[j] = true,
                    None => changed.push((*uid, shape)),
                }
            }
            let after: Vec<&K::Shape> = state
                .iter()
                .zip(&used)
                .filter(|(_, u)| !**u)
                .map(|((b, _), _)| &b.shape)
                .collect();
            if after.is_empty() {
                continue;
            }
            // The state before's bodies, but those the replay and this
            // state both have as they are.
            let mut kept = vec![false; before_state.len()];
            for (j, _) in used.iter().enumerate().filter(|(_, u)| **u) {
                if let Some(i) = (0..before_state.len())
                    .find(|&i| !kept[i] && before_state[i].1.same(&state[j].1))
                {
                    kept[i] = true;
                }
            }
            let before: Vec<&K::Shape> = before_state
                .iter()
                .zip(&kept)
                .filter(|(_, k)| !**k)
                .map(|((b, _), _)| &b.shape)
                .collect();
            // Per body, each gone edge with the set it fits best: whose
            // dressup the state has there (where it meets the edge's faces
            // and its middle lie on the state's faces), else whose size
            // leaves the distance the edge's midpoint has from the state.
            let mut found: Vec<(BodyUid, Vec<SetGone>)> = Vec::new();
            for (uid, shape) in changed {
                let clock = std::time::Instant::now();
                let consumed =
                    match refs::consumed_edges(kernel, shape, &after, &before, &least_depth) {
                        Ok(c) => c,
                        Err(e) => {
                            last_error = Some(e);
                            continue;
                        }
                    };
                if consumed.is_empty() {
                    continue;
                }
                let fits = match section_fits(kernel, shape, &consumed, sections, &after) {
                    Ok(f) => f,
                    Err(e) => {
                        last_error = Some(e);
                        continue;
                    }
                };
                let edges: Vec<SetGone> = consumed
                    .iter()
                    .zip(fits)
                    .map(|(gone, fit)| {
                        let wedge = gone.wedge.unwrap_or(std::f64::consts::FRAC_PI_2);
                        let off = |i: usize| {
                            let e = sections[i][0].depth(wedge);
                            (gone.distance - e).abs() / e.max(1e-9)
                        };
                        let set = (0..sets.len())
                            .min_by(|&a, &b| {
                                (fit[a] > FIT)
                                    .cmp(&(fit[b] > FIT))
                                    .then(off(a).total_cmp(&off(b)))
                            })
                            .unwrap_or(0);
                        SetGone {
                            set,
                            name: gone.name.to_string(),
                            distance: gone.distance,
                            off: off(set),
                            fit: fit[set],
                            fits: fit[set] <= FIT,
                            smooth: gone
                                .wedge
                                .is_some_and(|w| w > std::f64::consts::PI - refs::SMOOTH_WEDGE),
                            concave: gone.across.is_some_and(|a| !a.convex),
                        }
                    })
                    .collect();
                if crate::tracing() {
                    eprintln!(
                        "import: state {q} {uid}: {} gone edges in {:.2} s",
                        consumed.len(),
                        clock.elapsed().as_secs_f64()
                    );
                    for (gone, e) in consumed.iter().zip(&edges) {
                        eprintln!(
                            "import: state {q} {uid}: gone {} length {:.3} distance {:.4} wedge {:.1} {} set {} off {:.3} fit {:.4}",
                            e.name,
                            gone.length,
                            gone.distance,
                            gone.wedge.unwrap_or(f64::NAN).to_degrees(),
                            gone.across.map_or("?", |a| if a.convex {
                                "convex"
                            } else {
                                "concave"
                            }),
                            e.set,
                            e.off,
                            e.fit
                        );
                    }
                }
                found.push((uid, edges));
            }
            if let Some(g) = lazy.as_deref_mut()
                && g.own == Some(q)
                && found.iter().any(|(_, e)| e.iter().any(|e| !e.smooth))
            {
                g.own_gone = true;
            }
            // The edges whose dressup the state has (at the distance its
            // size leaves at their corner angle, and with its faces through
            // the points where it meets theirs): at once, then one tangent
            // chain after the other in the dump's order of the sets and edges
            // (OCCT fails some contours together that build one by one).
            // Then those edges with the gone edges that continue them
            // tangentially (a rounding that ends where its edge runs on
            // tangentially takes the next edge's middle away too, and the
            // kernel follows the chain); the edges whose dressup the state
            // has whatever their distance (beside a narrow wedge another
            // face of the state can be nearer than the rounding), with their
            // continuations. Then the looser guesses: those at that
            // distance (edges next to the rounded ones can be cut away too);
            // every gone edge; per set the largest group at one distance.
            // Edges between faces that meet tangentially are no dressup's.
            // First of all, those edges with the concave ones whose dressup
            // the state has at any distance: a rounding of a concave edge
            // whose face beside it is a strip narrower than the ball rolls
            // on the strip's far edge and leaves the edge much nearer the
            // state than the ball's depth (a fin's side strips under its
            // top's chamfer, mitcad#1388); the same set as the next where
            // there are none.
            for variant in [7, 0, 1, 2, 3, 4, 5, 6] {
                if variant == 7
                    && !found.iter().any(|(_, edges)| {
                        edges
                            .iter()
                            .any(|e| !e.smooth && e.fits && e.concave && e.off > 0.1)
                    })
                {
                    continue;
                }
                let mut defs = Vec::new();
                for (uid, edges) in &found {
                    let mut by_set: Vec<SetEdges> =
                        (0..sets.len()).map(|i| (i, Vec::new())).collect();
                    let shape = bodies.iter().find(|(b, _, _)| b == uid).map(|(_, s, _)| s);
                    for (i, list) in by_set.iter_mut() {
                        let i = *i;
                        let mine: Vec<&SetGone> =
                            edges.iter().filter(|e| e.set == i && !e.smooth).collect();
                        let chosen: Vec<&SetGone> = match variant {
                            0..=2 => mine
                                .iter()
                                .copied()
                                .filter(|e| e.fits && e.off <= 0.1)
                                .collect(),
                            3 => mine.iter().copied().filter(|e| e.fits).collect(),
                            4 => mine.iter().copied().filter(|e| e.off <= 0.1).collect(),
                            5 => mine.clone(),
                            7 => mine
                                .iter()
                                .copied()
                                .filter(|e| e.fits && (e.off <= 0.1 || e.concave))
                                .collect(),
                            _ => largest_group(&mine),
                        };
                        list.extend(chosen.into_iter().map(|e| e.name.clone()));
                        if matches!(variant, 2 | 3)
                            && !list.is_empty()
                            && let Some(shape) = shape
                        {
                            let more = tangent_continuations(kernel, shape, list, &mine);
                            list.extend(more);
                        }
                    }
                    if variant == 1 {
                        for (i, list) in &by_set {
                            let chains = match shape {
                                Some(shape) => tangent_chains(kernel, shape, list),
                                None => vec![list.clone()],
                            };
                            for chain in chains {
                                defs.push(make(&uid.to_string(), &[(*i, chain)]));
                            }
                        }
                    } else if by_set.iter().any(|(_, l)| !l.is_empty()) {
                        defs.push(make(&uid.to_string(), &by_set));
                    }
                }
                // One chain is no new candidate.
                if variant == 1 && defs.len() < 2 {
                    continue;
                }
                if !defs.is_empty() && seen.insert(dressup_key(&defs)) {
                    let note = match variant {
                        0 | 7 => format!("edges whose dressup ASM history state {q} has"),
                        1 => format!(
                            "edges whose dressup ASM history state {q} has, one tangent chain at a time"
                        ),
                        _ => format!("edges found against ASM history state {q}"),
                    };
                    candidates.push(Candidate {
                        core: CandidateCore::of(defs),
                        note: Some(note),
                        guess: true,
                        predicted: None,
                        input_provenance: InputProvenance::Inferred,
                        first: false,
                        along_vectors: false,
                    });
                }
            }
        }
        if let Some(g) = lazy {
            g.done = g.states >= count;
            g.seen = seen;
            if g.given {
                return Ok(candidates);
            }
            g.given = !candidates.is_empty();
        }
        first.extend(candidates);
        if first.is_empty() {
            return Err(match named_error {
                Some(e) => format!(
                    "{e}; {}",
                    last_error.unwrap_or_else(|| {
                        "no edge of the replay is gone in the next history states".to_owned()
                    })
                ),
                None => last_error.unwrap_or_else(|| {
                    "its edges were not decoded, and no edge of the replay is gone in the next history states"
                        .to_owned()
                }),
            });
        }
        Ok(first)
    }

    /// The dressup of edges given by fingerprints (every set's), by body.
    /// The stream decoder's edges (`_f3d`) as [`refs::dressup_edge_match`]
    /// finds them (a two-distance chamfer's sides decoded, mitcad#96:
    /// [`Importer::decoded_sides`]); an external dump's by their middles.
    /// With the other edges of sliver faces beside edges found
    /// ([`refs::FoundEdge::sliver_twin`], mitcad#224), the same with them
    /// too as a second definition.
    fn dressup_by_fingerprints(
        &self,
        fingerprints: &[Vec<&Fingerprint>],
        sections: &[Vec<Section>],
        make: &dyn Fn(&str, &[SetEdges]) -> Value,
        inputs_read: bool,
    ) -> Result<(Candidate, Option<Candidate>), String> {
        let replay = fingerprints
            .iter()
            .flatten()
            .any(|fp| fp.f3d.is_some())
            .then(|| refs::ReplayEdges::of(self.doc));
        // The edges found for each input, by set.
        let mut found_by_set: Vec<(usize, Vec<refs::FoundEdge>)> = Vec::new();
        // The inputs the replay lacks (their place in `found_by_set`, the
        // input and the error): parts of a replay edge, looked for together
        // below (mitcad#1437).
        let mut missing: Vec<(usize, &Fingerprint, String)> = Vec::new();
        for (i, fps) in fingerprints.iter().enumerate() {
            for (j, fp) in fps.iter().enumerate() {
                let edges = match &replay {
                    Some(replay) if fp.f3d.is_some() => {
                        let error = |e: refs::DressupEdgeFailure| {
                            let context = fp
                                .f3d
                                .as_ref()
                                .and_then(|f| f.found.as_deref())
                                .map(|found| format!(" (decoder: {found})"))
                                .unwrap_or_default();
                            format!("edge set {i}, input {j}: {e}{context}")
                        };
                        // (mitcad#3998) An edge no history state held, by
                        // the side faces its names give, before its stored
                        // curve (which keeps the body as it was when the
                        // item was last computed). Its names' faces are
                        // kept for the later inputs (mitcad#4003).
                        let by_faces = self.dressup_edge_by_side_faces(replay, fp);
                        if let Some(edges) = &by_faces {
                            self.remember_unstated_names(fp, edges);
                        }
                        match by_faces
                            .map(Ok)
                            .unwrap_or_else(|| self.match_dressup_edge(replay, fp))
                        {
                            Ok(edges) => edges,
                            // (Kept as a lost pick, mitcad#7372.)
                            Err(_) if self.preserve.lost.get() => self.lost_pick()?,
                            Err(e @ refs::DressupEdgeFailure::MissingInReplay) => {
                                missing.push((found_by_set.len(), *fp, error(e)));
                                Vec::new()
                            }
                            Err(e) => return Err(error(e)),
                        }
                    }
                    _ => match refs::resolve_edge(self.doc, fp) {
                        Some((body, name)) => vec![refs::FoundEdge {
                            body,
                            name,
                            mid: [0.0; 3],
                            direction: None,
                            chosen_from_multiple: false,
                            sliver_twin: false,
                        }],
                        // (Kept as a lost pick, mitcad#7372.)
                        None if self.preserve.lost.get() => self.lost_pick()?,
                        None => return Err("an edge was not found in the replay".to_owned()),
                    },
                };
                if crate::tracing() {
                    let names: Vec<String> = edges.iter().map(|e| e.name.to_string()).collect();
                    eprintln!(
                        "import: edge set {i}, input {j}: middle {:.3?} length {:.3?}: {names:?}",
                        fp.mid_point.map(crate::geom::mm3),
                        fp.length.map(crate::geom::mm)
                    );
                }
                found_by_set.push((i, edges));
            }
        }
        // The inputs that are parts of one replay edge, by set: the edge
        // with the first of them (mitcad#1437).
        if let (Some(replay), false) = (&replay, missing.is_empty()) {
            let mut found_parts: Vec<usize> = Vec::new();
            for i in 0..fingerprints.len() {
                let (at, fps): (Vec<usize>, Vec<&Fingerprint>) = missing
                    .iter()
                    .filter(|(at, _, _)| found_by_set[*at].0 == i)
                    .map(|(at, fp, _)| (*at, *fp))
                    .unzip();
                if fps.len() < 2 {
                    continue;
                }
                for (parts, edge) in self.match_dressup_edge_parts(replay, &fps) {
                    // (The others have no edge of their own.)
                    found_by_set[at[parts[0]]].1.push(edge);
                    found_parts.extend(parts.iter().map(|&k| at[k]));
                }
            }
            missing.retain(|(at, _, _)| !found_parts.contains(at));
        }
        if let Some((_, _, e)) = missing.into_iter().next() {
            return Err(e);
        }
        let alone = self.dressup_of_found(
            fingerprints.len(),
            &found_by_set,
            false,
            sections,
            make,
            inputs_read,
        );
        let twins = found_by_set
            .iter()
            .any(|(_, edges)| edges.iter().any(|e| e.sliver_twin))
            .then(|| {
                self.dressup_of_found(
                    fingerprints.len(),
                    &found_by_set,
                    true,
                    sections,
                    make,
                    inputs_read,
                )
            });
        Ok((alone, twins))
    }

    /// [`Importer::dressup_by_fingerprints`]'s definition of the edges found
    /// (for each input its set and edges), with the sliver faces' twins or
    /// without them.
    fn dressup_of_found(
        &self,
        sets: usize,
        found_by_set: &[(usize, Vec<refs::FoundEdge>)],
        twins: bool,
        sections: &[Vec<Section>],
        make: &dyn Fn(&str, &[SetEdges]) -> Value,
        inputs_read: bool,
    ) -> Candidate {
        let mut by_body: Vec<(BodyUid, Vec<SetEdges>)> = Vec::new();
        let mut found_edges: Vec<refs::FoundEdge> = Vec::new();
        let mut chosen = false;
        for (i, edges) in found_by_set {
            // With a sliver's twin the pair is the choice (its flag).
            chosen |= match edges.iter().find(|e| e.sliver_twin) {
                Some(twin) if twins => twin.chosen_from_multiple,
                _ => edges
                    .iter()
                    .any(|e| !e.sliver_twin && e.chosen_from_multiple),
            };
            for e in edges.iter().filter(|e| twins || !e.sliver_twin) {
                let entry = match by_body.iter_mut().position(|(b, _)| *b == e.body) {
                    Some(k) => &mut by_body[k].1,
                    None => {
                        let sets = (0..sets).map(|i| (i, Vec::new())).collect();
                        by_body.push((e.body, sets));
                        &mut by_body.last_mut().expect("pushed").1
                    }
                };
                let name = e.name.to_string();
                if !entry[*i].1.contains(&name) {
                    entry[*i].1.push(name);
                }
                found_edges.push(e.clone());
            }
        }
        let defs: Vec<Value> = by_body
            .iter()
            .map(|(body, edges)| {
                let mut def = make(&body.to_string(), edges);
                self.decoded_sides(&mut def, *body, edges, sections, &found_edges);
                def
            })
            .collect();
        // The sides of two distances and of an asymmetric fillet's offsets
        // come from the edges' directions.
        let sides_read =
            !defs.iter().any(|def: &Value| {
                def["sets"].as_array().into_iter().flatten().any(|s| {
                    s["size"]["type"] == "two_distances" || s["size"]["type"] == "asymmetric"
                })
            }) || found_edges.iter().all(|e| e.direction.is_some());
        let input_provenance = if chosen {
            InputProvenance::Inferred
        } else if inputs_read && sides_read && !found_edges.is_empty() {
            InputProvenance::Read
        } else {
            InputProvenance::Unknown
        };
        Candidate {
            core: CandidateCore::of(defs),
            note: None,
            guess: false,
            predicted: None,
            input_provenance,
            first: false,
            along_vectors: false,
        }
    }

    // Edges found by their names (mitcad#96).

    /// A two-distance chamfer's sides in a definition made of `edges`
    /// (mitcad#96): the file's first distance is taken to lie on the face
    /// on the left of the edge's own direction in the file (the face whose
    /// coedge runs along the edge), MitCad's on the first face of the edge's
    /// name unless `flip` ([`refs::first_face_on_left`]). A distance and
    /// angle lie on that face too where the file's flag (`isFlipped`, the
    /// set's `flip` as decoded) is off and on the other face where it is on
    /// (mitcad#343: the replay's names order an edge's faces either way, so
    /// that the flag taken against the name's first face put the chamfer on
    /// the wrong face of every other replay). An asymmetric fillet's first
    /// offset (`offsetOne`) lies there in the same way, on the other face
    /// where its flag is on (mitcad#3922: in the file its offsets are on
    /// the faces as a distance and angle's, the flag swapping them; the
    /// size's `flip` carries it). A tangent chain
    /// takes the reading of most of its edges (the kernel carries the side
    /// of the chain's first edge along it); a set whose chains differ is
    /// split. Sets of equal distances and edges whose side is not known
    /// keep the set's `flip`. The other reading stays a guess after it.
    fn decoded_sides(
        &self,
        def: &mut Value,
        body: BodyUid,
        edges: &[SetEdges],
        sections: &[Vec<Section>],
        found: &[refs::FoundEdge],
    ) {
        if (def["type"] != "chamfer" && def["type"] != "fillet")
            || found.iter().all(|e| e.direction.is_none())
        {
            return;
        }
        let fillet = def["type"] == "fillet";
        let Some(shape) = crate::body_scope::bodies(self.doc)
            .iter()
            .find(|b| b.uid == body)
            .map(|b| b.shape.clone())
        else {
            return;
        };
        let kernel = self.doc.kernel();
        let Some(sets) = def["sets"].as_array() else {
            return;
        };
        // The definition's sets are the non-empty ones, in order.
        let index: Vec<usize> = edges
            .iter()
            .filter(|(_, e)| !e.is_empty())
            .map(|(i, _)| *i)
            .collect();
        let mut out = Vec::new();
        for (k, set) in sets.iter().enumerate() {
            let unequal = index
                .get(k)
                .and_then(|&i| sections.get(i))
                .and_then(|s| s.first())
                .is_some_and(|s| match *s {
                    Section::Chamfer(a, b) => (a - b).abs() > 1e-9 * a.max(b),
                    _ => false,
                });
            // A distance and angle: the file's flag says which side of the
            // edge the distance is measured on (mitcad#343).
            // (An asymmetric fillet's flag as a distance and angle's.)
            let asymmetric = fillet && set["size"]["type"] == "asymmetric";
            let angled = set["size"]["type"] == "distance_angle" || asymmetric;
            if fillet && (!asymmetric || !unequal) {
                out.push(set.clone());
                continue;
            }
            if !angled && (set["size"]["type"] != "two_distances" || !unequal) {
                out.push(set.clone());
                continue;
            }
            let flag = if fillet {
                &set["size"]["flip"]
            } else {
                &set["flip"]
            };
            let flip = flag.as_bool().unwrap_or(false);
            let names: Vec<String> = set["edges"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e.as_str().map(str::to_owned))
                .collect();
            let mut groups: Vec<(bool, Vec<String>)> = Vec::new();
            for chain in tangent_chains(kernel, &shape, &names) {
                // (Each edge's reading; the kernel takes the side of the
                // chain's first edge in its own order, so the most edges'.)
                let flips: Vec<bool> = chain
                    .iter()
                    .filter_map(|name| {
                        let e = found
                            .iter()
                            .find(|e| e.body == body && e.name.to_string() == *name)?;
                        refs::first_face_on_left(kernel, &shape, e)
                            .map(|left| if angled { left == flip } else { !left })
                    })
                    .collect();
                if crate::tracing() {
                    eprintln!(
                        "import: [{:.2}] {} set {k}: the file's flag {flip}, by the edges' sides \
                         {flips:?}",
                        crate::trace_clock(),
                        set["size"]["type"]
                    );
                }
                let flipped = flips.iter().filter(|&&f| f).count();
                let f = match flipped * 2 {
                    _ if flips.is_empty() => flip,
                    n if n == flips.len() => flips[0],
                    n => n > flips.len(),
                };
                match groups.last_mut() {
                    Some((g, list)) if *g == f => list.extend(chain),
                    _ => groups.push((f, chain)),
                }
            }
            for (f, list) in groups {
                let mut s = set.clone();
                s["edges"] = json!(list);
                if fillet {
                    s["size"]["flip"] = json!(f);
                } else {
                    s["flip"] = json!(f);
                }
                out.push(s);
            }
        }
        def["sets"] = Value::Array(out);
    }

    /// The edges found by their names one tangent chain at a time (a
    /// feature per chain and set: the kernel builds some chains only one by
    /// one, mitcad#96), when that makes more than one feature.
    fn by_chains(&self, c: &Candidate) -> Option<Candidate> {
        let kernel = self.doc.kernel();
        let mut defs = Vec::new();
        for def in &c.defs {
            let body = def["body"].as_str()?;
            let shape = crate::body_scope::bodies(self.doc)
                .iter()
                .find(|b| b.uid.to_string() == body)?
                .shape
                .clone();
            let mut chained = Vec::new();
            for set in def["sets"].as_array()? {
                let edges: Vec<String> = set["edges"]
                    .as_array()?
                    .iter()
                    .filter_map(|e| e.as_str().map(str::to_owned))
                    .collect();
                for (k, chain) in tangent_chains(kernel, &shape, &edges)
                    .into_iter()
                    .enumerate()
                {
                    let mut one = set.clone();
                    one["edges"] = json!(chain);
                    if k > 0 {
                        crate::lost_edges::without_optional_edges(&mut one);
                    }
                    let mut d = def.clone();
                    d["sets"] = json!([one]);
                    chained.push((chain, d));
                }
            }
            defs.extend(against_renumbering(chained).into_iter().map(|(_, d)| d));
        }
        (defs.len() > c.defs.len()).then(|| Candidate {
            core: CandidateCore::of(defs),
            note: Some(format!("{BY_NAME}, one tangent chain at a time")),
            guess: true,
            predicted: None,
            input_provenance: c.input_provenance,
            first: false,
            along_vectors: false,
        })
    }

    /// Candidate `c` (the edges found by their names, the `lost` ones the
    /// file no longer has left out) with the edges that join each set's
    /// edges end to end along a face they all share ([`joining_edges`]), at
    /// most `lost` of them in all: where the lost references named the
    /// pieces of one chain between the edges found (a rounding along a
    /// torus's edges with a plane and with narrow faces between, whose
    /// references to the narrow faces' edges are lost, mitcad#343). None
    /// when no set has such edges.
    fn with_joining_edges(&self, c: &Candidate, lost: usize) -> Option<Candidate> {
        let kernel = self.doc.kernel();
        let mut defs = c.defs.clone();
        let mut added = 0;
        for def in &mut defs {
            let body = def["body"].as_str()?.to_owned();
            let shape = crate::body_scope::bodies(self.doc)
                .iter()
                .find(|b| b.uid.to_string() == body)?
                .shape
                .clone();
            let ends = edge_ends(kernel, &shape);
            for set in def["sets"].as_array_mut()? {
                let kept: Vec<String> = set["edges"]
                    .as_array()?
                    .iter()
                    .filter_map(|e| e.as_str().map(str::to_owned))
                    .collect();
                let more = joining_edges(&kept, &ends, lost - added, 1e-6);
                added += more.len();
                if let Some(edges) = set["edges"].as_array_mut() {
                    edges.extend(more.into_iter().map(Value::String));
                }
            }
        }
        (added > 0).then_some(Candidate {
            core: CandidateCore::of(defs),
            note: None,
            guess: true,
            predicted: None,
            input_provenance: InputProvenance::Inferred,
            first: false,
            along_vectors: false,
        })
    }
}

/// The placement (mm) of an item that moves the body it works on as a whole
/// ([`Importer::moved_after`]), or that scales it alike along every axis
/// about a known place (`_whole_centre`, mm, mitcad#6547); None for any other
/// item.
fn whole_move(item: &TimelineItem) -> Option<Transform> {
    let object_type = item.object_type()?;
    if !matches!(object_type, "MoveFeature" | "ScaleFeature") || item.is_suppressed == Some(true) {
        return None;
    }
    let Some(Detail::Other(detail)) = &item.detail else {
        return None;
    };
    if object_type == "ScaleFeature" {
        let centre: [f64; 3] = serde_json::from_value(detail.get("_whole_centre")?.clone()).ok()?;
        let factor = detail.get("scaleFactor")?.get("value")?.as_f64()?;
        let scaled = Transform::scale(centre, [factor; 3]);
        return (scaled.is_finite() && factor > 0.0).then_some(scaled);
    }
    if detail.get("_whole") != Some(&json!(true)) {
        return None;
    }
    let m: [[f64; 4]; 4] = serde_json::from_value(detail.get("transform")?.clone()).ok()?;
    let moved = Transform {
        linear: std::array::from_fn(|r| std::array::from_fn(|c| m[r][c])),
        translation: std::array::from_fn(|r| mm(m[r][3])),
    };
    (moved.is_finite() && moved.is_rigid()).then_some(moved)
}

/// The inverse of moves and scales alike along every axis one after another
/// ([`whole_move`]): a rotation times one factor, whose square is the length
/// of a row squared, and a translation.
fn taken_back(moved: &Transform) -> Transform {
    let m = &moved.linear;
    let square: f64 = m[0].iter().map(|v| v * v).sum();
    let linear: [[f64; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| m[c][r] / square));
    let t = moved.translation;
    Transform {
        linear,
        translation: linear.map(|row| -(row[0] * t[0] + row[1] * t[1] + row[2] * t[2])),
    }
}

/// The stored final bodies' shapes, a single one taken back by `moved`
/// ([`Importer::moved_after`]) to where it lay before those moves. None
/// where they do not build.
pub(crate) fn stored_shapes<K: crate::ImportKernel>(
    oracle: &mut crate::history::Oracle<'_, K::Shape>,
    kernel: &K,
    moved: Option<Transform>,
) -> Option<Vec<K::Shape>> {
    let shapes: Vec<K::Shape> = oracle
        .final_bodies()
        .ok()?
        .into_iter()
        .map(|b| b.shape)
        .collect();
    match moved {
        Some(moved) if shapes.len() == 1 => {
            let back = kernel
                .transform_shape(&shapes[0], &taken_back(&moved), None)
                .ok()?;
            Some(vec![back])
        }
        _ => Some(shapes),
    }
}

/// Every edge of `shape` by name with its two end points (the edges whose
/// ends the kernel does not give left out).
fn edge_ends<K: Kernel>(kernel: &K, shape: &K::Shape) -> Vec<(String, [[f64; 3]; 2])> {
    use mitcad_model::EdgeName;
    use mitcad_model::datum::PathParameter;
    let Ok(edges) = kernel.edges(shape) else {
        return Vec::new();
    };
    edges
        .into_iter()
        .filter_map(|e| {
            let text = e.name?;
            let name: EdgeName = text.parse().ok()?;
            let at = |f: f64| {
                kernel
                    .path_point(
                        shape,
                        std::slice::from_ref(&name),
                        PathParameter::Fraction(f),
                    )
                    .ok()
                    .map(|p| p.point)
            };
            Some((text, [at(0.0)?, at(1.0)?]))
        })
        .collect()
}

/// The edges of `ends` (every edge of a body by name with its end points)
/// that join the edges `kept` end to end along a face all of them share:
/// edges of that face, not kept, from an end of one kept edge to an end of
/// another (within `tol`). Of the faces the kept edges share, the one face
/// with such edges, at most `limit` of them; none where no face or more
/// than one has them, or where one has more than `limit`.
fn joining_edges(
    kept: &[String],
    ends: &[(String, [[f64; 3]; 2])],
    limit: usize,
    tol: f64,
) -> Vec<String> {
    use mitcad_model::EdgeName;
    let faces_of = |name: &str| -> Option<[String; 2]> {
        let e: EdgeName = name.parse().ok()?;
        Some([e.faces()[0].to_string(), e.faces()[1].to_string()])
    };
    if kept.len() < 2 || limit == 0 {
        return Vec::new();
    }
    // The faces all kept edges share.
    let Some(first) = faces_of(&kept[0]) else {
        return Vec::new();
    };
    let mut common: Vec<String> = first.to_vec();
    common.dedup();
    for k in &kept[1..] {
        let Some(f) = faces_of(k) else {
            return Vec::new();
        };
        common.retain(|c| f.contains(c));
    }
    // Which kept edge an end point is an end of.
    let kept_ends: Vec<(usize, [f64; 3])> = kept
        .iter()
        .enumerate()
        .filter_map(|(i, k)| ends.iter().find(|(n, _)| n == k).map(|(_, p)| (i, p)))
        .flat_map(|(i, p)| p.iter().map(move |q| (i, *q)))
        .collect();
    let kept_at = |p: [f64; 3]| -> Vec<usize> {
        kept_ends
            .iter()
            .filter(|(_, q)| geom::distance(p, *q) <= tol)
            .map(|(i, _)| *i)
            .collect()
    };
    let mut found: Vec<Vec<String>> = Vec::new();
    for face in &common {
        let joins: Vec<String> = ends
            .iter()
            .filter(|(name, [a, b])| {
                !kept.contains(name)
                    && faces_of(name).is_some_and(|f| f.contains(face))
                    && geom::distance(*a, *b) > tol
                    && {
                        let (at_a, at_b) = (kept_at(*a), kept_at(*b));
                        at_a.iter().any(|i| at_b.iter().any(|j| i != j))
                    }
            })
            .map(|(name, _)| name.clone())
            .collect();
        if !joins.is_empty() {
            found.push(joins);
        }
    }
    match found.as_slice() {
        [one] if one.len() <= limit => one.clone(),
        _ => Vec::new(),
    }
}

/// The note of a fillet's or chamfer's edges found by their names.
const BY_NAME: &str = "edges found by their names in the file";

/// Whether a set's decoded tangency weight is other than 1 (mitcad#4862):
/// on a tangent set of constant radius or chord length it shapes the
/// rounding, the conic through the rolling ball's contact points whose
/// middle weight is the weight times the circular arc's (the stored blends
/// of such a set, weight 2, are that conic in every section across the
/// edge; the sets of weight 1 are rolling balls).
fn weighted_tangent(s: &EdgeSet) -> bool {
    param(&s.tangency_weight)
        .and_then(|p| p.value)
        .is_some_and(|v| (v - 1.0).abs() > 1e-9)
}

/// A deliberately narrow fillet path whose modelling inputs are all
/// decoded fields. The native option decoder supplies the set's tangent
/// flag and continuity and the feature's corner flag; their absence must
/// not acquire read provenance from the translator's defaults. A G1
/// constant fillet does not use tangency weight, side orientation or a
/// variable-radius start vertex; a G2 one (mitcad#3878: built with the
/// stored rounding's own cross-section) needs its decoded tangency weight.
/// Replay resolution is checked separately.
fn read_constant_fillet_inputs(d: &FilletDetail) -> bool {
    if d.is_rolling_ball_corner != Some(true) {
        return false;
    }
    let continuity_read = |s: &EdgeSet| match s.continuity.as_deref() {
        // (A weighted one's decoded weight shapes it, mitcad#4862.)
        Some("TangentSurfaceContinuityType") => {
            d.is_g2 != Some(true)
                && (!weighted_tangent(s)
                    || param(&s.tangency_weight)
                        .is_some_and(|p| p.value.is_some_and(|v| (0.1..=2.0).contains(&v))))
        }
        Some("CurvatureSurfaceContinuityType") => param(&s.tangency_weight)
            .is_some_and(|p| p.value.is_some_and(|v| (0.1..=2.0).contains(&v))),
        _ => false,
    };
    d.edge_sets.as_ref().is_some_and(|sets| {
        !sets.is_empty()
            && sets.iter().all(|s| {
                s.edge_set_type.as_deref() == Some("ConstantRadiusFilletEdgeSet")
                    && param(&s.radius).is_some_and(|p| {
                        p.unit.as_deref() == Some("mm")
                            && p.value.is_some_and(|v| v.is_finite() && v > 0.0)
                    })
                    && s.is_tangent_chain.is_some()
                    && continuity_read(s)
                    && named_edges_read(&s.edges)
            })
    })
}

/// Whether every input of a fillet of variable radius sets is a decoded
/// field (mitcad#3687), as [`read_constant_fillet_inputs`] for constant
/// ones: each set's start and end radius and its mid radii lengths with
/// their positions plain numbers, the start vertex at the start point of
/// the set's edge (`sizes`, the sets' translated sizes, have it), a G1
/// set with its tangent flag, and edges named by the stream.
fn read_variable_fillet_inputs(d: &FilletDetail, sizes: &[Value]) -> bool {
    if d.is_rolling_ball_corner != Some(true) || d.is_g2 == Some(true) {
        return false;
    }
    let length = |r: Option<&Reference>| {
        r.and_then(Reference::parameter).is_some_and(|p| {
            p.unit.as_deref() == Some("mm") && p.value.is_some_and(|v| v.is_finite() && v > 0.0)
        })
    };
    d.edge_sets.as_ref().is_some_and(|sets| {
        !sets.is_empty()
            && sets.len() == sizes.len()
            && sets.iter().zip(sizes).all(|(s, size)| {
                let radii = s.mid_radii.as_deref().unwrap_or_default();
                let mid = size["mid"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                s.edge_set_type.as_deref() == Some("VariableRadiusFilletEdgeSet")
                    && length(s.start_radius.as_ref())
                    && length(s.end_radius.as_ref())
                    && radii.iter().all(|r| length(Some(r)))
                    && radii.len() == mid.len()
                    && mid
                        .iter()
                        .all(|m| m["position"].as_f64().is_some_and(|v| v > 0.0 && v < 1.0))
                    && size["start_vertex"].is_string()
                    && s.is_tangent_chain.is_some()
                    && s.continuity.as_deref() == Some("TangentSurfaceContinuityType")
                    && named_edges_read(&s.edges)
            })
    })
}

/// Whether every input of a full round fillet is a decoded field
/// (mitcad#4375): its one set the full round, tangent continuous, with its
/// tangent flag and its side edges proven by the item's history step (or
/// named by the stream). A full round has no size.
fn read_full_round_fillet_inputs(d: &FilletDetail) -> bool {
    d.is_rolling_ball_corner.is_some()
        && d.edge_sets.as_ref().is_some_and(|sets| {
            sets.len() == 1
                && sets.iter().all(|s| {
                    s.edge_set_type.as_deref() == Some(mitcad_f3d_design::inputs::FULL_ROUND)
                        && s.continuity.as_deref() == Some("TangentSurfaceContinuityType")
                        && s.is_tangent_chain.is_some()
                        && s.edges.as_ref().is_some_and(|e| e.len() >= 2)
                        && named_edges_read(&s.edges)
                })
        })
}

/// Whether every input of a fillet of asymmetric sets is a decoded field
/// (mitcad#3922), as [`read_constant_fillet_inputs`] for constant ones:
/// the feature's corner flag, each set's two offsets as lengths, its side
/// flag (`isFlipped`) and tangent flag, and edges named by the stream. The
/// set's continuity flag is not an input: the rounding is the conic
/// tangent to both faces whatever it says. Which face takes the first
/// offset comes from the edges' directions (checked with the candidate).
fn read_asymmetric_fillet_inputs(d: &FilletDetail) -> bool {
    if d.is_rolling_ball_corner.is_none() {
        return false;
    }
    let length = |r: &Option<Reference>| {
        param(r).is_some_and(|p| {
            p.unit.as_deref() == Some("mm") && p.value.is_some_and(|v| v.is_finite() && v > 0.0)
        })
    };
    d.edge_sets.as_ref().is_some_and(|sets| {
        !sets.is_empty()
            && sets.iter().all(|s| {
                s.edge_set_type.as_deref() == Some("AsymmetricFilletEdgeSet")
                    && length(&s.offset_one)
                    && length(&s.offset_two)
                    && s.is_flipped.is_some()
                    && s.is_tangent_chain.is_some()
                    && named_edges_read(&s.edges)
            })
    })
}

/// Whether every input of an equal-distance or two-distance chamfer is a
/// decoded field (mitcad#186): the corner type, each set's size
/// parameters, tangent-chain option (the set record's own byte) and edges
/// named by the stream. A two-distance chamfer's sides come from the
/// edges' directions in the file, so that the other reading stays a guess
/// after it; a distance-and-angle chamfer's angle side is not decoded.
/// Replay resolution is checked separately (the edges found, not chosen
/// from several).
fn read_chamfer_inputs(d: &ChamferDetail) -> bool {
    let two = match d.chamfer_type.as_deref() {
        Some("EqualDistanceChamferType") => false,
        Some("TwoDistancesChamferType") => true,
        _ => return false,
    };
    let sized = |r: &Option<Reference>| {
        param(r).is_some_and(|p| {
            p.unit.as_deref().is_some_and(|u| !u.is_empty())
                && p.value.is_some_and(|v| v.is_finite() && v > 0.0)
        })
    };
    d.corner_type.is_some()
        && d.edge_sets.as_ref().is_some_and(|sets| {
            !sets.is_empty()
                && sets.iter().all(|s| {
                    let sizes = if two {
                        sized(&s.distance_one) && sized(&s.distance_two)
                    } else {
                        sized(&s.distance)
                    };
                    sizes && s.is_tangent_chain.is_some() && named_edges_read(&s.edges)
                })
        })
}

/// The edges of a dressup's sets without those the file names but its
/// history no longer has: both faces of the edge are there with no edge
/// between them, or a face of it is gone. The file's own operation takes
/// the other edges only (the API reference dumps list just the edges that
/// resolve for most items whose edges the decoder left unresolved for
/// these reasons; the history checks the rest, which a decoder's own
/// failure to find a face does not hold), and how many were left out; None
/// when there are none of that kind or none is left.
fn without_stale_edges<'a>(
    sets: &[Vec<&'a Fingerprint>],
) -> Option<(Vec<Vec<&'a Fingerprint>>, usize)> {
    let stale = |fp: &Fingerprint| {
        fp.mid_point.is_none()
            && fp.f3d.as_ref().is_some_and(|f| {
                f.found.as_deref().is_some_and(|t| {
                    t.starts_with("no edge between the faces named")
                        || t.starts_with("a face of the edge is not in the history")
                        // (A suppressed item's edge noted so since
                        // mitcad#4177, which the import looks for on its
                        // replay first.)
                        || t == mitcad_f3d_design::inputs::NO_STATE_UNMADE_FACE
                })
            })
    };
    let dropped = sets.iter().flatten().filter(|fp| stale(fp)).count();
    let kept: Vec<Vec<&Fingerprint>> = sets
        .iter()
        .map(|s| s.iter().copied().filter(|fp| !stale(fp)).collect())
        .collect();
    (dropped > 0 && kept.iter().any(|s| !s.is_empty())).then_some((kept, dropped))
}

/// The edges of a suppressed dressup's sets without the one the decoder
/// found only some states before the state the item would work on
/// (mitcad#6282: a rounding of a bore's two rims, one of which an item
/// between took away; the original application lists the other edge alone):
/// the file no longer has that edge at the item. Asked only where the
/// replay did not find every edge. None where there is no such edge, or
/// more than one (which of them the replay lacks is not known then), or no
/// other.
fn without_earlier_edge<'a>(
    sets: &[Vec<&'a Fingerprint>],
) -> Option<(Vec<Vec<&'a Fingerprint>>, usize)> {
    let earlier = |fp: &Fingerprint| {
        fp.f3d
            .as_ref()
            .and_then(|f| f.found.as_deref())
            .is_some_and(mitcad_f3d_design::inputs::found_before_suppressed)
    };
    if sets.iter().flatten().filter(|fp| earlier(fp)).count() != 1 {
        return None;
    }
    let kept: Vec<Vec<&Fingerprint>> = sets
        .iter()
        .map(|s| s.iter().copied().filter(|fp| !earlier(fp)).collect())
        .collect();
    kept.iter().any(|s| !s.is_empty()).then_some((kept, 1))
}

/// Whether every edge of a set is one the stream decoder named (its
/// recipe and entities) with its middle and length. An edge of a face the
/// set selects (a `bounded_face` recipe, which the decoder turned into
/// the face's edges) is named by the face's recipe: the set input says it
/// selects the face's edges (`edge_groups`, `set_selects` 16), so that
/// every one of them is read. An edge the decoder found in no state is
/// read by the curve its input stores where it stores one
/// ([`refs::by_stored_curve`], mitcad#3987), or by the two side faces its
/// names give (mitcad#3998: the import found the edge between them, or
/// there is no candidate).
fn named_edges_read(edges: &Option<Vec<Reference>>) -> bool {
    edges.as_ref().is_some_and(|edges| {
        !edges.is_empty()
            && edges.iter().all(|r| match r {
                // An edge the item's history step proves (mitcad#4375): the
                // file states it, as it does an edge its names find.
                Reference::Edge(fp)
                    if fp.f3d.as_ref().is_some_and(|f| {
                        f.found
                            .as_deref()
                            .is_some_and(mitcad_f3d_design::inputs::proven_by_step)
                    }) =>
                {
                    fp.mid_point
                        .is_some_and(|p| p.iter().all(|v| v.is_finite()))
                        && fp.length.is_some_and(|v| v.is_finite() && v > 0.0)
                }
                Reference::Edge(fp) if crate::side_faces::side_face_names(fp).is_some() => fp
                    .f3d
                    .as_ref()
                    .is_some_and(|f| f.object_id.is_some() && f.recipe.as_deref() == Some("edge")),
                Reference::Edge(fp) => {
                    let by_curve = refs::by_stored_curve(fp);
                    let fp = by_curve.as_ref().unwrap_or(&**fp);
                    fp.mid_point
                        .is_some_and(|p| p.iter().all(|v| v.is_finite()))
                        && fp.length.is_some_and(|v| v.is_finite() && v > 0.0)
                        && fp.f3d.as_ref().is_some_and(|f| {
                            f.object_id.is_some()
                                && (f.recipe.as_deref() == Some("edge")
                                    || (f.recipe.as_deref() == Some("bounded_face")
                                        && f.found
                                            .as_deref()
                                            .is_some_and(|t| t.ends_with("(an edge of a face)"))))
                                && f.entities.as_ref().is_some_and(|e| !e.is_empty())
                        })
                }
                _ => false,
            })
    })
}

/// A candidate once with each set of participants (none: all bodies).
/// A sketch made on a face for an extrusion of faces (mitcad#169): its
/// definition, the keys of its regions on the faces, the first region's
/// centre and the sketch's normal.
/// A sketch already in the timeline has its uid (a string) for its
/// definition ([`Importer::part_face_sketch`]).
type FaceSketch = (Value, Vec<String>, [f64; 3], [f64; 3]);

/// The profile of a part of an item in another component taken where the
/// item's own operation stands ([`Importer::part_face_sketch`],
/// mitcad#1347): the faces, whether they are read, and the sketch made on
/// them there.
pub type PartFaceSketch = (
    Vec<(BodyUid, FaceName, f64)>,
    bool,
    (Value, Vec<String>, [f64; 3], [f64; 3]),
);

/// A face sketch added to the timeline ([`Importer::make_face_sketch`]): its
/// uid, the keys of its regions on the faces, the first one's centre and
/// the sketch's normal.
type MadeFaceSketch = (FeatureUid, Vec<String>, [f64; 3], [f64; 3]);

/// The definitions of an extrusion of regions of a face sketch
/// ([`FaceSketch`]), `extrude` given the sketch to name in its profiles:
/// the sketch's definition and the extrusion on it (`$0`), or the
/// extrusion alone on a sketch already in the timeline.
fn on_face_sketch(sketch: &Value, extrude: impl FnOnce(&str) -> Value) -> Vec<Value> {
    match sketch.as_str() {
        Some(uid) => vec![extrude(uid)],
        None => vec![sketch.clone(), extrude("$0")],
    }
}

/// An extrusion candidate that takes the regions `keys` of its sketch
/// `sketch` too (the faces its profile selects, mitcad#169), those it
/// does not take already.
fn with_face_regions(c: &mut Candidate, sketch: &str, keys: &[String]) {
    if let Some(Value::Array(profiles)) = c.defs.last_mut().map(|d| &mut d["profiles"]) {
        for key in keys {
            let p = json!({"sketch": sketch, "region": key});
            if !profiles.contains(&p) {
                profiles.push(p);
            }
        }
    }
}

/// The candidates of a surface item (`isSolid` false, mitcad#455): each
/// definition a surface (`surface`), a new body without participants that
/// changes no volume.
pub(crate) fn surface_candidates(mut candidates: Vec<Candidate>) -> Vec<Candidate> {
    for c in &mut candidates {
        for def in &mut c.defs {
            def["surface"] = json!(true);
            if def["operation"] != "new_component" {
                def["operation"] = json!("new_body");
            }
            if let Some(map) = def.as_object_mut() {
                map.remove("participants");
            }
        }
        c.predicted = None;
    }
    let mut kept: Vec<Candidate> = Vec::new();
    for c in candidates {
        if !kept.iter().any(|k| k.defs == c.defs) {
            kept.push(c);
        }
    }
    kept
}

/// Relative tolerance of an item's change of volume against its prism's
/// (mitcad#6282).
const WHOLE_PRISM: f64 = 1e-4;

/// Whether a join's state adds the whole of its tool, a prism of `volume`
/// (mm³): no part of the tool lies in the body already.
fn adds_whole_prism(change: f64, volume: f64) -> bool {
    volume > 0.0 && (change - volume).abs() <= WHOLE_PRISM * volume
}

/// The join `c` of an extrusion with the body `target` its tool touches
/// only along an edge or at a point (mitcad#6282: a ring on the end of an
/// adapter, their circles sharing an arc). Two solids that share no face
/// are not one solid, so MitCad's extrusion makes the tool a body of its
/// own; the file keeps both in the one body, and a later join closes them
/// into one solid. The extrusion as a new body, then a join of the two that
/// stays one body (`one_body`), as every join of a file's bodies that do
/// not touch comes in (mitcad#2986). The profile, the extent, the operation
/// and the body are the file's own, as in `c`.
fn joined_at_an_edge(c: &Candidate, target: &str) -> Candidate {
    let mut joined = c.clone();
    for def in joined.defs.iter_mut().filter(|d| d["type"] == "extrude") {
        def["operation"] = json!("new_body");
        if let Some(o) = def.as_object_mut() {
            o.remove("participants");
        }
    }
    let tool = format!("${}.b0", joined.defs.len() - 1);
    joined
        .defs
        .push(json!({"type": "combine", "target": target, "tools": [tool],
        "operation": "join", "keep_tools": false, "one_body": true}));
    let note = "joined where it touches the body along an edge only, both in one body as the file \
                keeps them";
    joined.note = Some(match &c.note {
        Some(n) => format!("{n}; {note}"),
        None => note.to_owned(),
    });
    joined
}

pub fn with_participants(c: &Candidate, options: &[Vec<String>]) -> Vec<Candidate> {
    options
        .iter()
        .enumerate()
        .map(|(i, participants)| {
            let mut c = c.clone();
            // The first option retains the decoded selection (or the
            // existing all-body default). Later options replace it with
            // all bodies or the bodies changed by the stored history.
            if i > 0 {
                c.input_provenance = InputProvenance::Inferred;
            }
            if !participants.is_empty() {
                // (Not on a sketch the candidate makes for faces it
                // extrudes.)
                for def in c.defs.iter_mut().filter(|d| d["type"] != "sketch") {
                    def["participants"] = json!(participants);
                }
            }
            c
        })
        .collect()
}

/// An edge set's index with the names of its edges.
type SetEdges = (usize, Vec<String>);

/// A gone edge and the edge set it fits best.
#[derive(Debug, Clone)]
struct SetGone {
    set: usize,
    name: String,
    /// How far its midpoint is from the next state.
    distance: f64,
    /// How far that is off the set's expected distance (relative).
    off: f64,
    /// How far the set's dressup there is off the next state's faces
    /// (relative to its size, beyond [`FIT_ABSOLUTE`]).
    fit: f64,
    /// Whether the next state has the set's dressup there.
    fits: bool,
    /// Whether its faces meet tangentially (no dressup's input).
    smooth: bool,
    /// Whether its faces meet in a concave edge.
    concave: bool,
}

/// How far (relative to its size) the points of a dressup at an edge may
/// be off the next state's faces, beyond [`FIT_ABSOLUTE`] mm: the contact
/// points are where the faces are tangent to it, and the middle of a
/// rounding between curved faces is only near the plane formula's.
const FIT: f64 = 0.05;
const FIT_ABSOLUTE: f64 = 1e-3;

/// Per gone edge and edge set, how far the points of the set's dressup at
/// the edge (any of its cross sections) are off the faces of `after`:
/// the largest of their distances beyond [`FIT_ABSOLUTE`], relative to the
/// size; infinite where the edge's faces give no cross section.
fn section_fits<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    gone: &[refs::GoneEdge],
    sections: &[Vec<Section>],
    after: &[&K::Shape],
) -> Result<Vec<Vec<f64>>, String> {
    let mut points = Vec::new();
    let mut owners = Vec::new();
    for (k, edge) in gone.iter().enumerate() {
        for (i, list) in sections.iter().enumerate() {
            for section in list {
                if let Some(p) = refs::section_points(kernel, shape, edge, *section) {
                    owners.push((k, i, section.size()));
                    points.extend(p);
                }
            }
        }
    }
    let mut fits = vec![vec![f64::INFINITY; sections.len()]; gone.len()];
    if points.is_empty() {
        return Ok(fits);
    }
    let distances = refs::nearest_boundary(kernel, after, &points)?;
    for (n, (k, i, size)) in owners.into_iter().enumerate() {
        let worst = distances[3 * n..3 * n + 3]
            .iter()
            .fold(0.0_f64, |a, &d| a.max(d));
        let fit = (worst - FIT_ABSOLUTE).max(0.0) / size.max(1e-9);
        fits[k][i] = fits[k][i].min(fit);
    }
    Ok(fits)
}

/// The chains of one body's rounding, a feature each one after another
/// (`Importer::by_chains`), in an order in which no feature
/// takes away an edge whose number a later feature's edge counts on
/// (mitcad#4450). Every chain's edges are named on the body before the
/// first of them, and where several edges lie between the same two faces
/// their names number them (`E{…|…}#0`, `#1`, …) in a geometric order of
/// the edges there: a feature that rounds `#0` leaves the others to be
/// numbered from `#0` again, so a later feature's `#2` named another
/// edge or none ("edge … no longer exists after …": twelve rib-top
/// edges, three against each of four walls, each a chain of its own).
/// Rounding the highest number first leaves the lower ones where they
/// were. Where the chains' order shifts no later name, it stays as it is;
/// otherwise the chains go by their highest number, highest first, the
/// order kept among equal ones.
fn against_renumbering<T>(chains: Vec<(Vec<String>, T)>) -> Vec<(Vec<String>, T)> {
    use mitcad_model::EdgeName;
    // Each chain's numbered edges: their name without the number, and
    // the number.
    let numbered: Vec<Vec<(String, u32)>> = chains
        .iter()
        .map(|(chain, _)| {
            chain
                .iter()
                .filter_map(|n| {
                    let mut name: EdgeName = n.parse().ok()?;
                    let index = name.index.take()?;
                    Some((name.to_string(), index))
                })
                .collect()
        })
        .collect();
    let shifts = numbered.iter().enumerate().any(|(i, earlier)| {
        numbered[i + 1..].iter().any(|later| {
            earlier
                .iter()
                .any(|(a, k)| later.iter().any(|(b, l)| a == b && k < l))
        })
    });
    if !shifts {
        return chains;
    }
    let mut keyed: Vec<(i64, (Vec<String>, T))> = numbered
        .iter()
        .map(|n| n.iter().map(|(_, k)| i64::from(*k)).max().unwrap_or(-1))
        .zip(chains)
        .collect();
    keyed.sort_by_key(|(highest, _)| std::cmp::Reverse(*highest));
    keyed.into_iter().map(|(_, chain)| chain).collect()
}

/// Whether two of the tangent chains `defs` ([`Importer::by_chains`], one
/// definition per chain) round one face full from both its sides: their
/// edges border two or more faces in common, by the faces' names
/// (mitcad#5400). The two sides of a fin rounded full along its top share
/// the top and the faces the chains run on to (its outer end, its slope);
/// chains round separate holes, or along far edges of one large face, have
/// one face in common at most.
fn chains_round_a_face_full(defs: &[Value]) -> bool {
    use mitcad_model::EdgeName;
    let faces_of = |def: &Value| {
        let mut faces = std::collections::BTreeSet::new();
        for set in def["sets"].as_array().into_iter().flatten() {
            for edge in set["edges"].as_array().into_iter().flatten() {
                if let Some(name) = edge.as_str().and_then(|e| e.parse::<EdgeName>().ok()) {
                    faces.extend(name.faces().iter().map(ToString::to_string));
                }
            }
        }
        faces
    };
    let faces: Vec<std::collections::BTreeSet<String>> = defs.iter().map(faces_of).collect();
    faces.iter().enumerate().any(|(i, a)| {
        faces[i + 1..]
            .iter()
            .any(|b| a.intersection(b).nth(1).is_some())
    })
}

/// The order of a dressup's edges found by their names and its tangent
/// chains ([`Importer::by_chains`]), for the trace (mitcad#5400).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChainOrder {
    /// The chains before the whole definition (an adjust pattern repeats
    /// the item).
    ChainsFirst,
    /// The whole definition first: two chains round one face full.
    WholeFirstFullRound,
    /// The whole definition first.
    WholeFirst,
}

/// [`ChainOrder`]: `chains` when the edges make more than one chain,
/// `full_round` when two of the chains round one face full from both its
/// sides ([`chains_round_a_face_full`]), `chains_first` when the chains go
/// before the whole definition. None without chains.
fn dressup_chain_order(chains: bool, full_round: bool, chains_first: bool) -> Option<ChainOrder> {
    if !chains {
        return None;
    }
    Some(if chains_first {
        ChainOrder::ChainsFirst
    } else if full_round {
        ChainOrder::WholeFirstFullRound
    } else {
        ChainOrder::WholeFirst
    })
}

/// Edges (by name) in tangent chains, as a fillet follows them: edges
/// that share an end where their tangents are parallel, in the order of
/// their first edges. Ends within the import's geometric tolerance are one
/// (mitcad#1343): two edges of a vertex end on their curves within the
/// vertex's tolerance, and an extrusion's end face whose loop joins the
/// sketch's curves with the edges of the face it lies on (mitcad#1138)
/// has its curves' ends 1 to 2 µm apart there, which split a rounding of
/// 44 edges round a ring into 9 features that no longer built.
fn tangent_chains<K: Kernel>(kernel: &K, shape: &K::Shape, names: &[String]) -> Vec<Vec<String>> {
    use mitcad_model::EdgeName;
    use mitcad_model::datum::PathParameter;
    // Each edge's two ends: the point and the tangent there.
    type Ends = Option<[([f64; 3], [f64; 3]); 2]>;
    let ends: Vec<Ends> = names
        .iter()
        .map(|n| {
            let name: EdgeName = n.parse().ok()?;
            let at = |f: f64| {
                kernel
                    .path_point(
                        shape,
                        std::slice::from_ref(&name),
                        PathParameter::Fraction(f),
                    )
                    .ok()
                    .map(|p| (p.point, p.tangent))
            };
            Some([at(0.0)?, at(1.0)?])
        })
        .collect();
    let within = refs::geometric_tolerance().max(1e-6);
    let mut chain: Vec<usize> = (0..names.len()).collect();
    fn root(chain: &mut [usize], mut i: usize) -> usize {
        while chain[i] != i {
            chain[i] = chain[chain[i]];
            i = chain[i];
        }
        i
    }
    for a in 0..names.len() {
        for b in a + 1..names.len() {
            let (Some(ea), Some(eb)) = (&ends[a], &ends[b]) else {
                continue;
            };
            let joined = ea.iter().any(|(pa, ta)| {
                eb.iter().any(|(pb, tb)| {
                    let parallel = geom::unit(*ta)
                        .zip(geom::unit(*tb))
                        .is_some_and(|(u, v)| geom::norm(geom::cross(u, v)) < 1e-3);
                    geom::distance(*pa, *pb) < within && parallel
                })
            });
            if joined {
                let (ra, rb) = (root(&mut chain, a), root(&mut chain, b));
                chain[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    let mut out: Vec<(usize, Vec<String>)> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let r = root(&mut chain, i);
        match out.iter_mut().find(|(k, _)| *k == r) {
            Some((_, list)) => list.push(name.clone()),
            None => out.push((r, vec![name.clone()])),
        }
    }
    out.into_iter().map(|(_, list)| list).collect()
}

/// The edges of `pool` (gone edges, by name) not in `chosen` that lie in a
/// tangent chain with one of `chosen`, in the pool's order.
fn tangent_continuations<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    chosen: &[String],
    pool: &[&SetGone],
) -> Vec<String> {
    let mut names = chosen.to_vec();
    names.extend(
        pool.iter()
            .filter(|e| !chosen.contains(&e.name))
            .map(|e| e.name.clone()),
    );
    if names.len() == chosen.len() {
        return Vec::new();
    }
    tangent_chains(kernel, shape, &names)
        .into_iter()
        .filter(|chain| chain.iter().any(|n| chosen.contains(n)))
        .flatten()
        .filter(|n| !chosen.contains(n))
        .collect()
}

/// What tells fillet or chamfer definitions apart: each with its sets'
/// edges sorted.
fn dressup_key(defs: &[Value]) -> Vec<String> {
    defs.iter()
        .map(|d| {
            let mut d = d.clone();
            for set in d["sets"].as_array_mut().into_iter().flatten() {
                if let Some(edges) = set["edges"].as_array_mut() {
                    edges.sort_by_key(Value::to_string);
                }
            }
            d.to_string()
        })
        .collect()
}

/// What the decoder says of an edge it found no edge for when the faces the
/// file names are not in the history state the item was made from, or no edge
/// lies between them: the file's own reference does not resolve there.
const LOST_REFERENCES: [&str; 2] = [
    "a face of the edge is not in the history state",
    "no edge between the faces named",
];

/// How many of a fillet's or chamfer's edge references do not resolve in the
/// file's own history (the faces they name are not in the state the item
/// was made from, or no edge lies between them): `(lost, all)`. The
/// application that wrote the file reports such references as lost and keeps
/// the geometry the item had before (its health warning says the edge
/// references are lost and the cached geometry is used): the items with such
/// references are those the API reference dumps report so (*What stays open
/// (decoder)* in `docs/f3d-learning.md`). None when the item is not a fillet or chamfer
/// or has none.
pub(crate) fn lost_edge_references(detail: &Detail) -> Option<(usize, usize)> {
    let sets: Vec<&EdgeSet> = match detail {
        Detail::Fillet(d) => d.edge_sets.iter().flatten().collect(),
        Detail::Chamfer(d) => d.edge_sets.iter().flatten().collect(),
        _ => return None,
    };
    let (mut lost, mut all) = (0, 0);
    for edge in sets.iter().flat_map(|s| s.edges.iter().flatten()) {
        let Reference::Edge(fp) = edge else { continue };
        all += 1;
        let found = fp.f3d.as_ref().and_then(|f| f.found.as_deref());
        if found.is_some_and(|f| LOST_REFERENCES.contains(&f)) {
            lost += 1;
        }
    }
    (lost > 0).then_some((lost, all))
}

/// How many of the curves an extrusion's or revolution's profile names its
/// sketch no longer has, and how many it names in all
/// ([`crate::profiles::stale_curves`]): the sketch was edited after the
/// item was made, and its regions need not be the profile (mitcad#379: one
/// circle the profile named was deleted, and the sketch's one region left
/// is the projected circle round it; mitcad#4649: a revolution whose one
/// curve is gone, where none of the sketch's regions gives the result the
/// file stores). None when the sketch has every curve it names.
pub(crate) fn profile_curves_gone(detail: &Detail) -> Option<(usize, usize)> {
    let other = match detail {
        Detail::Extrude(d) => &d.other,
        Detail::Revolve(d) => &d.other,
        _ => return None,
    };
    crate::profiles::stale_curves(other.get("_f3d_profile_loops")?)
}

/// The largest group of edges at one distance (within 3 %) from the state
/// after a rounding.
fn largest_group<'a>(edges: &[&'a SetGone]) -> Vec<&'a SetGone> {
    let mut best: Vec<&SetGone> = Vec::new();
    for e in edges {
        let d = e.distance;
        let group: Vec<&SetGone> = edges
            .iter()
            .copied()
            .filter(|x| (x.distance - d).abs() <= 0.03 * d.max(1e-9))
            .collect();
        if group.len() > best.len() {
            best = group;
        }
    }
    best
}

/// Whether the region `r` is narrower than `tolerance` (mm): twice its
/// area over its sampled boundary's length ([`slivers_among`]).
fn narrower_than(r: &Region, tolerance: f64) -> bool {
    let length = |ring: &[[f64; 2]]| {
        ring.iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]))
            .sum::<f64>()
    };
    let boundary = length(&r.outline) + r.holes.iter().map(|h| length(h)).sum::<f64>();
    2.0 * r.area <= tolerance * boundary
}

/// Of `regions`, the keys of the slivers: those narrower than the import's
/// tolerance `tolerance` (mm), twice their area over their boundary's
/// length, where a wider one is among them; none where every region is a
/// sliver (mitcad#4069, mitcad#5500).
fn slivers_among(regions: &[&Region], tolerance: f64) -> Vec<String> {
    let wide = |r: &Region| !narrower_than(r, tolerance);
    if !regions.iter().any(|r| wide(r)) {
        return Vec::new();
    }
    regions
        .iter()
        .filter(|r| !wide(r))
        .map(|r| r.profile.key.to_string())
        .collect()
}

/// Of the slivers `slivers` ([`slivers_among`]) among the regions
/// `chosen`, those whose areas with the wider regions' make the area the
/// item's change asks of the sketch's regions (`target`, mm²,
/// [`regions_target_area`]) where that tells them apart (mitcad#5944):
/// some but not all of them, their areas with the wider regions' within
/// half the smallest sliver's area of `target`, so that taking any other
/// choice of them in or out leaves the change farther off. None otherwise
/// (no target, every sliver or none, no choice close enough, more than
/// twelve slivers).
///
/// A point inside a sliver tells little of its material, so a probed set
/// comes with all its slivers and without them ([`RegionSet::variants`]);
/// the change tells which belong to the profile. The report #1997 design's
/// Extrude2 left out a half ring 1.8e-4 mm wide (0.028 mm²) and a strip
/// 9e-5 mm wide (0.0027 mm²) but took a wedge 0.0035 mm² between two lines
/// 1.3e-4 rad apart and the arc across them: its state's side wall lies on
/// the one line, and without the wedge the replay's lay on the other, which
/// moved the corner with the arc 0.12 mm along it.
///
/// A speck, a sliver smaller than a square of the import's tolerance
/// `tolerance` (mm) on a side, is no part of that choice and is never kept
/// (mitcad#5975): no area the change asks for tells it, and a point inside
/// it tells nothing of its material. Counted with the others, its area
/// made half the smallest sliver's too small for any choice to come that
/// close: once a triangle of 3e-9 mm² beside the half ring was a region,
/// Extrude2's probed set held four slivers, none was kept, and Extrude2
/// took the set without the wedge (0.25 mm³ short of its state, and
/// within the volume tolerance).
fn slivers_by_area(
    chosen: &[&Region],
    slivers: &[String],
    target: Option<f64>,
    tolerance: f64,
) -> Option<Vec<String>> {
    let target = target.filter(|t| t.is_finite() && *t > 0.0)?;
    let speck = tolerance * tolerance;
    let sliver: Vec<(String, f64)> = chosen
        .iter()
        .map(|r| (r.profile.key.to_string(), r.area))
        .filter(|(k, a)| slivers.contains(k) && a.abs() >= speck)
        .collect();
    if sliver.len() < 2 || sliver.len() > 12 {
        return None;
    }
    let wide: f64 = chosen
        .iter()
        .filter(|r| !slivers.contains(&r.profile.key.to_string()))
        .map(|r| r.area)
        .sum();
    let smallest = sliver
        .iter()
        .map(|(_, a)| a.abs())
        .fold(f64::INFINITY, f64::min);
    if smallest.is_nan() || smallest <= 0.0 || smallest.is_infinite() {
        return None;
    }
    // (The choice whose area comes nearest, by a bit per sliver.)
    let mut best: Option<(f64, u32)> = None;
    for mask in 0u32..(1u32 << sliver.len()) {
        let area: f64 = sliver
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, (_, a))| a)
            .sum();
        let off = (wide + area - target).abs();
        if best.is_none_or(|(b, _)| off < b) {
            best = Some((off, mask));
        }
    }
    let (off, mask) = best?;
    let all = (1u32 << sliver.len()) - 1;
    if mask == 0 || mask == all || off > 0.5 * smallest {
        return None;
    }
    Some(
        sliver
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, (k, _))| k.clone())
            .collect(),
    )
}

/// The profile area (mm²) an extrusion's history change `change` (mm³)
/// asks of its sketch's regions over the length `swept` (mm), less the
/// area `faces` (mm²) of the faces its profile selects besides them; None
/// where nothing is left. Where the faces stay out of the replay's profile
/// (`regions_alone`: they could not be projected into a sketch an earlier
/// feature already uses) and their prism cannot hold the change, the
/// change is the regions' alone (mitcad#5561: a cut whose profile selects a
/// face of 1050 mm² and two slivers of its sketch takes away 0.031 mm² over
/// 25 mm, the slivers alone; with the face's area taken off nothing was
/// left, and no area search ran).
fn regions_target_area(change: f64, swept: f64, faces: f64, regions_alone: bool) -> Option<f64> {
    if swept.is_nan() || swept <= 1e-6 || !change.is_finite() {
        return None;
    }
    let area = change.abs() / swept;
    let less_faces = area - faces;
    if less_faces > 1e-9 {
        Some(less_faces)
    } else if regions_alone && area > 1e-9 {
        Some(area)
    } else {
        None
    }
}

/// Why an extrusion of faces alone that no state of the file checks has no
/// definition (W-167): its faces were `found` but none could be made of
/// them, or one was not found: the file holds it in no state (no point on
/// it, only its names), or no body built here has it.
fn no_face_profile(faces: &[Reference], found: bool) -> &'static str {
    let named_only = faces
        .iter()
        .any(|r| matches!(r, Reference::Face(fp) if fp.point_on_face.is_none()));
    if found {
        "the faces its profile selects were found, but no extrusion of them could be defined"
    } else if named_only {
        "a face its profile selects was not found: no state stored in the file holds it, and no face built here is the one its name gives"
    } else {
        "a face its profile selects was not found on the bodies built here"
    }
}

/// Up to `k` sets of regions (indices into `areas`, which is sorted,
/// largest first) of any size whose total area is within 5 % of `target`
/// (the regions' areas come from sampled outlines), nearest first. A
/// depth-first search with a bounded number of steps.
fn area_subsets(areas: &[f64], target: f64, k: usize) -> Vec<Vec<usize>> {
    struct Search {
        areas: Vec<f64>,
        /// The area of the regions from i on.
        rest: Vec<f64>,
        target: f64,
        tolerance: f64,
        steps: usize,
        best: Vec<(f64, Vec<usize>)>,
        k: usize,
    }
    impl Search {
        fn visit(&mut self, i: usize, sum: f64, chosen: &mut Vec<usize>) {
            if self.steps == 0 {
                return;
            }
            self.steps -= 1;
            let off = (sum - self.target).abs();
            if !chosen.is_empty() && off <= self.tolerance {
                let worst = self.best.last().map(|(o, _)| *o);
                if self.best.len() < self.k || worst.is_some_and(|w| off < w) {
                    self.best.push((off, chosen.clone()));
                    self.best.sort_by(|a, b| a.0.total_cmp(&b.0));
                    self.best.truncate(self.k);
                }
            }
            if i >= self.areas.len()
                || sum + self.rest[i] < self.target - self.tolerance
                || sum > self.target + self.tolerance
            {
                return;
            }
            // With region i, then without it.
            chosen.push(i);
            self.visit(i + 1, sum + self.areas[i], chosen);
            chosen.pop();
            self.visit(i + 1, sum, chosen);
        }
    }
    if target.is_nan() || target <= 0.0 || areas.is_empty() {
        return Vec::new();
    }
    let mut rest = vec![0.0; areas.len() + 1];
    for i in (0..areas.len()).rev() {
        rest[i] = rest[i + 1] + areas[i];
    }
    let mut search = Search {
        areas: areas.to_vec(),
        rest,
        target,
        tolerance: 0.05 * target,
        steps: 200_000,
        best: Vec::new(),
        k,
    };
    search.visit(0, 0.0, &mut Vec::new());
    search.best.into_iter().map(|(_, c)| c).collect()
}

/// The region sets `sets` (the probed ones, then those of the area the
/// change asks for, [`area_subsets`]) with each probed set of slivers alone
/// (its regions all in `narrow`, narrower than the import's tolerance,
/// [`narrower_than`]) and smaller than the area the change asks of the
/// sketch's regions (`target`, mm²) after the sets of that area that hold
/// all its regions (mitcad#5975). A distance extent's change is at most its
/// profile's area times the length it sweeps, so a profile smaller than
/// `target` (by more than the 5 % the area search allows) cannot make the
/// change: the probe found some of its regions and missed others (a point
/// inside a sliver tells little of its material), and the sets that add
/// the missing area to them come first.
///
/// Those sets take over what the probe found, too (mitcad#6087). A probed
/// set counts as making the state's own change, whatever its size, and the
/// candidates are ranked by how near their change comes to the state's: the
/// short set came first again whatever its place here, and was not left out
/// as too small to make the change ([`crate::feasible_any`]). Without the
/// probe it is judged by its own prism.
///
/// The report #1997 design's Extrude8 cuts a half ring 1.8e-4 mm wide and a
/// strip 9e-5 mm wide (0.031 mm² over 25 mm), and with them a triangle of
/// 3e-9 mm² between the ring's arc and two lines that meet just outside
/// it. The probe finds the triangle alone; taken alone it cut 8e-8 mm³ of
/// the file's 0.775, and within the tolerance of the file's faces
/// everywhere it was taken, the half ring left standing. Without the
/// triangle the half ring and the strip left it standing as a prism of
/// three faces the file's state does not have.
fn area_sets_before_short_probes(
    mut sets: Vec<RegionSet>,
    target: f64,
    narrow: &std::collections::HashSet<String>,
) -> Vec<RegionSet> {
    if !target.is_finite() || target <= 0.0 {
        return sets;
    }
    // (The area search's tolerance, `area_subsets`.)
    let tolerance = 0.05 * target;
    let of_target: Vec<bool> = sets
        .iter()
        .map(|s| s.probe.is_none() && s.guess && (s.area - target).abs() <= tolerance)
        .collect();
    let mut placed = vec![false; sets.len()];
    let mut order = Vec::with_capacity(sets.len());
    for i in 0..sets.len() {
        if placed[i] {
            continue;
        }
        let short = sets[i].probe.is_some()
            && !sets[i].keys.is_empty()
            && sets[i].keys.iter().all(|k| narrow.contains(k))
            && sets[i].area < target - tolerance;
        if short {
            let holding: Vec<usize> = (0..sets.len())
                .filter(|&j| of_target[j] && sets[i].keys.iter().all(|k| sets[j].keys.contains(k)))
                .collect();
            if !holding.is_empty() {
                let found = sets[i].probe.take();
                for j in holding {
                    sets[j].probe = sets[j].probe.or(found);
                    if !placed[j] {
                        placed[j] = true;
                        order.push(j);
                    }
                }
            }
        }
        placed[i] = true;
        order.push(i);
    }
    let mut slots: Vec<Option<RegionSet>> = sets.into_iter().map(Some).collect();
    order.into_iter().filter_map(|i| slots[i].take()).collect()
}

/// The file's curves of a sketch ([`Importer::file_curves`]).
struct FileCurves {
    /// Their geometry by their ids.
    curves: HashMap<String, Geometry>,
    /// The ids of the construction curves and centre lines.
    construction: HashSet<String>,
    /// The ids of the linked curves (projections of the model's edges),
    /// whose cuts a later change of the model can make newer than the
    /// profile (mitcad#5150).
    linked: HashSet<String>,
}

/// A feature's profile references: a list, or one profile (external dumps
/// may write `ExtrudeFeature.profile` as a single reference).
pub(crate) fn profiles_of(
    list: &Option<Vec<Reference>>,
    other: &serde_json::Map<String, Value>,
) -> Vec<Reference> {
    if let Some(list) = list {
        return list.clone();
    }
    match other.get("profile") {
        Some(Value::Object(map)) => vec![Reference::from_map(map.clone())],
        _ => Vec::new(),
    }
}

/// Whether the file's offset of an extent up to a face runs against the
/// sweep (mitcad#3765): the file moves the face along its own outward
/// normal, MitCad's offset is along the sweep (positive is longer), so a
/// face facing back towards the profile (its normal against the sweep's
/// direction) takes the offset negated. A ring extruded up to the ceiling
/// of a pocket (a face facing down, the sweep going up) with 0.2 mm stops
/// 0.2 mm short of it, as the file's body.
pub(crate) fn offset_against_sweep(def: &Definition) -> bool {
    let (Some(Reference::Face(face)), Some(along)) = (&def.entity, def.direction_hint) else {
        return false;
    };
    let Some(normal) = face.normal_at_point else {
        return false;
    };
    normal[0] * along[0] + normal[1] * along[1] + normal[2] * along[2] < -1e-9
}

/// For traces (mitcad#5112): the face an extent up to an object names
/// where the replay does not have it as it is, as the decoder found it:
/// where (`_f3d.found`), in which component's coordinates and occurrence,
/// its point and normal (mm), and the direction the file gives. The rank
/// 159 design's extrusion went up to the plane of a face the decoder found
/// 39.8 mm below its sketch, where the file's result lies above it.
// (Its fields are read through its Debug form, in the trace.)
#[allow(dead_code)]
#[derive(Debug, PartialEq)]
struct ExtentFaceSeen<'a> {
    /// Where the decoder found it (`_f3d.found`).
    found: Option<&'a str>,
    /// The component in whose coordinates its geometry is, where another
    /// than the item's (`_f3d.component`).
    component: Option<u64>,
    /// The document that owns it, where another (`_f3d.document`).
    document: Option<&'a str>,
    /// The record of the body it is on (`_f3d.stored`).
    stored: Option<&'a str>,
    /// How far the occurrence it was picked through moves its component
    /// (`_f3d.context`'s translation, mm).
    occurrence_moved: Option<[f64; 3]>,
    /// Its point and the normal there (mm).
    point: Option<[f64; 3]>,
    normal: Option<[f64; 3]>,
    /// Its surface: the type, the origin (mm) and the normal.
    surface: Option<&'a str>,
    surface_origin: Option<[f64; 3]>,
    surface_normal: Option<[f64; 3]>,
    /// The file's direction of the extent (`directionHint`,
    /// `isPositiveDirection`) and `isChained`.
    direction_hint: Option<[f64; 3]>,
    positive_direction: Option<bool>,
    chained: Option<bool>,
}

impl<'a> ExtentFaceSeen<'a> {
    /// None where the extent's object is not a face.
    fn of(def: &'a Definition) -> Option<Self> {
        let Some(Reference::Face(face)) = &def.entity else {
            return None;
        };
        let f3d = face.f3d.as_ref();
        let to_mm = |p: [f64; 3]| p.map(|x| x * 10.0);
        let surface = face.geometry.as_ref();
        Some(Self {
            found: f3d.and_then(|f| f.found.as_deref()),
            component: f3d.and_then(|f| f.component),
            document: f3d.and_then(|f| f.document.as_deref()),
            stored: f3d.and_then(|f| f.stored.as_deref()),
            occurrence_moved: f3d
                .and_then(|f| f.context)
                .map(|m| [m[0][3] * 10.0, m[1][3] * 10.0, m[2][3] * 10.0]),
            point: face.point_on_face.map(to_mm),
            normal: face.normal_at_point,
            surface: surface.and_then(|g| g.geometry_type.as_deref()),
            surface_origin: surface.and_then(|g| g.origin).map(to_mm),
            surface_normal: surface.and_then(|g| g.normal),
            direction_hint: def.direction_hint,
            positive_direction: def.is_positive_direction,
            chained: def.is_chained,
        })
    }
}

/// The side of a sketch's plane a body lies on (mitcad#4068), from how far
/// it reaches along the sketch's normal (`low` to `high`, mm): true against
/// the normal, false along it, touching the plane within `touch`; None for
/// a body on both sides.
fn body_side(low: f64, high: f64, touch: f64) -> Option<bool> {
    if high <= touch && low < -touch {
        Some(true)
    } else if low >= -touch && high > touch {
        Some(false)
    } else {
        None
    }
}

/// Whether a body that reaches from `low` to `high` along a sketch's
/// normal (mm) lies wholly on one side of the sketch's plane, farther from
/// it than `touch` (mitcad#5183): a profile in that plane starts apart from
/// the body, and the file's extrusion up to it ends at its first face.
fn body_apart(low: f64, high: f64, touch: f64) -> bool {
    low > touch || high < -touch
}

/// A length negated: an expression as `-(…)`, a number by its sign.
fn negated(v: Value) -> Value {
    match v {
        Value::String(s) => json!(format!("-({s})")),
        Value::Number(n) => json!(-n.as_f64().unwrap_or(0.0)),
        other => other,
    }
}

/// The sketch (timeline index) and the file's id of the sketch curve a
/// path entity of a profile names (an open path, mitcad#463).
fn path_curve(reference: &Reference) -> Option<(i64, String)> {
    let Reference::Other(map) = reference else {
        return None;
    };
    if map.get("_type").and_then(Value::as_str) != Some("PathEntity") {
        return None;
    }
    let entity = map.get("entity")?;
    if entity.get("kind").and_then(Value::as_str) != Some("sketch_entity") {
        return None;
    }
    Some((
        entity.get("sketch_timeline_index")?.as_i64()?,
        entity.get("id")?.as_str()?.to_owned(),
    ))
}

/// Whether two lists of region keys name the same regions.
fn same_keys(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && {
        let mut a: Vec<&String> = a.iter().collect();
        let mut b: Vec<&String> = b.iter().collect();
        a.sort();
        b.sort();
        a == b
    }
}

/// The sketch curves whose closed loops bound the regions `keys` of
/// `regions` together (mitcad#3770), as a profile of curves takes them
/// (`curve_loop.rs`): the curves of the pieces that bound one selected
/// region and no other one (a piece two selected regions share lies
/// inside their union). None when a region is not found, a bounding piece
/// is not a sketch curve's (a face's edge, a letter's outline), or a
/// curve bounds the union only along a part of it (another piece of it
/// lies inside the union or bounds only regions left out): the whole
/// curve would bound other areas. The regions the edges of the sketch's
/// face bound besides its curves are an arrangement of their own and do
/// not count.
pub(crate) fn boundary_curves(regions: &[Region], keys: &[String]) -> Option<Vec<String>> {
    use mitcad_model::topo::{CurveId, SegmentKey};
    let selected: Vec<&Region> = keys
        .iter()
        .map(|k| regions.iter().find(|r| r.profile.key.to_string() == *k))
        .collect::<Option<_>>()?;
    if selected.is_empty() {
        return None;
    }
    let pieces = |r: &Region| -> Vec<SegmentKey> {
        r.profile
            .loops
            .iter()
            .flat_map(|l| l.segments.iter().map(|s| s.key.clone()))
            .collect()
    };
    // How many selected regions each piece bounds.
    let mut count: HashMap<SegmentKey, usize> = HashMap::new();
    for region in &selected {
        for piece in pieces(region) {
            *count.entry(piece).or_default() += 1;
        }
    }
    let mut curves: Vec<CurveId> = Vec::new();
    for (piece, n) in &count {
        if *n == 1 && !curves.contains(&piece.curve) {
            curves.push(piece.curve.clone());
        }
    }
    // Every piece of each such curve, in any region, bounds the union. (Not
    // in a region bounded by the edges of the face the sketch lies on: the
    // face's edges cut the curves there into pieces of their own, which a
    // profile of curves, cut by its own curves only, does not have.)
    for region in regions.iter().filter(|r| !r.profile.face_bounded()) {
        for piece in pieces(region) {
            if curves.contains(&piece.curve) && count.get(&piece) != Some(&1) {
                return None;
            }
        }
    }
    let mut names: Vec<(u32, String)> = curves
        .iter()
        .map(|c| match c {
            CurveId::Curve(uid) => Some((uid.0, uid.curve_name())),
            _ => None,
        })
        .collect::<Option<_>>()?;
    names.sort();
    (!names.is_empty()).then(|| names.into_iter().map(|(_, n)| n).collect())
}

/// How far off the sketch plane (mm) [`Importer::filled_set`] looks for the
/// material an extrusion made: at each of these, so that a later pocket
/// near the plane does not hide it.
const FILLED_DEPTHS: [f64; 4] = [0.5, 1.5, 3.0, 6.0];

/// The depths (mm) at which an extrusion that reaches `d` from its start is
/// looked at: near its sketch (a deep cut through a thin body), across it,
/// and just above its floor (where a shallower pocket of the sketch keeps
/// material). (Sixteen steps across a long reach: a counterbore's ring 3.5
/// to 14.5 mm deep under a 117 mm cut fell between four, mitcad#2930, and was
/// cut as a region with no material.)
fn depths_across(d: f64) -> Vec<f64> {
    let steps = if d > 20.0 { 16 } else { 4 };
    [0.5, 1.5, 3.0]
        .into_iter()
        .filter(|&s| s < 0.25 * d)
        .chain((0..steps).map(|k| (k as f64 + 0.5) / steps as f64 * d))
        .chain([0.96 * d])
        .collect()
}

/// The depths at which an addition is looked at again where no point has
/// new material (in the stored bodies, `stored`, and not in those before the
/// item, `before`) at [`FILLED_DEPTHS`] on either side: across its own
/// `reach` (mm), where that goes on past those depths. None for a cut, where
/// some material is new, or where the reach is not known
/// *(mitcad#7117: a rib drawn on a pocket's floor and extruded 95 mm up to
/// the ring's top, its first 14 mm inside an earlier web: nothing told its
/// regions, and the pocket beside the rib was filled)*.
fn beyond_what_was_there(
    cut: bool,
    reach: Option<f64>,
    before: &[Vec<bool>; 2],
    stored: &[Vec<bool>; 2],
) -> Option<Vec<f64>> {
    let looked = FILLED_DEPTHS.iter().fold(0.0_f64, |m, &d| m.max(d));
    let reach = reach.filter(|&d| !cut && d > looked)?;
    let new = stored
        .iter()
        .zip(before)
        .any(|(s, b)| s.iter().zip(b).any(|(s, b)| *s && !*b));
    (!new).then(|| depths_across(reach))
}

/// How far off the sketch plane (mm) [`Importer::filled_set`] looks for the
/// material a cut without a distance (through all) took.
const CUT_DEPTHS: [f64; 6] = [0.5, 1.5, 3.5, 7.0, 15.0, 40.0];

/// Per region (its index): the shallowest and deepest depths (mm) at which
/// a cut emptied it ([`Importer::filled_set`]).
type EmptiedDepths = HashMap<usize, (f64, f64)>;

/// One side's result in [`Importer::filled_set`]: its evidence, the
/// regions it fills or empties, their emptied depths, a cut's regions
/// that keep their material whole, the points (mm) the stored bodies
/// empty in a cut's regions they empty only in part, and a cut's regions
/// with no material before it at any point.
type CutSide = (
    usize,
    Vec<usize>,
    EmptiedDepths,
    Vec<usize>,
    PartlyEmptied,
    Vec<usize>,
);

/// A cut's regions the stored bodies empty only in part: their emptied
/// points (mm).
type PartlyEmptied = HashMap<usize, Vec<[f64; 3]>>;

/// What the items after a cut may have emptied ([`Importer::may_remove_after`]).
#[derive(Debug, Clone, Default)]
pub struct LaterRemovals {
    /// An item that may empty material anywhere (not a cut whose walls are
    /// read): a hole, a pattern, a mirror, an unknown item.
    pub anywhere: bool,
    /// An item that may add material (an extrusion that adds, an unknown
    /// item).
    pub adds: bool,
    /// The later cuts' own wall points (mm) and their reach (one side's
    /// distance, mm; None where not known), one per cut.
    pub cuts: Vec<(Vec<[f64; 3]>, Option<f64>)>,
    /// For each of `cuts`, whether an item that may empty material
    /// anywhere comes before it (after the cut asking).
    pub anywhere_before: Vec<bool>,
    /// The later circular patterns that copy the cut asking: each one's
    /// axis (a point, mm, and a unit direction) and its copies' angles
    /// (radians).
    pub copies: Vec<([f64; 3], [f64; 3], Vec<f64>)>,
    /// An item that may empty material anywhere whose walls are not read
    /// (`anywhere` but for holes and patterns of holes with walls).
    pub unwalled: bool,
    /// The walls of the later holes and patterns of holes that have them
    /// (mm; the part reader's, mitcad#2929): points in the space their
    /// cylinders emptied.
    pub hole_walls: Vec<Vec<[f64; 3]>>,
    /// The later cuts that take the regions their file lists (the `.sldprt`
    /// import's `_profile_listed`, mitcad#5199): each one's sketch (timeline
    /// index) and its decoded loops (mitcad#5499).
    pub listed: Vec<(i64, Value)>,
    /// The sketches (timeline indices) of those of `listed` without walls:
    /// only their regions tell where they reached (mitcad#6490).
    pub listed_unwalled: Vec<i64>,
    /// An item that may empty material anywhere whose reach is not told:
    /// no walls read and no regions listed (mitcad#5499).
    pub unknown_reach: bool,
    /// The later additions that take the regions their file lists, as
    /// `listed` holds the later cuts (mitcad#2930).
    pub filled: Vec<(i64, Value)>,
    /// The later additions whose file lists their regions to be checked
    /// (`_profile_listed_check`): each one's sketch and its list
    /// (mitcad#6526).
    pub filled_checked: Vec<(i64, Value)>,
    /// The ends (mm) of the straight edges the later fillets round, as the
    /// file gives them (mitcad#7117).
    pub rounded: Vec<([f64; 3], [f64; 3])>,
}

impl LaterRemovals {
    /// Where the edges the later fillets round stand in a sketch at `frame`,
    /// those that run along `normal` (mm).
    fn rounded_along(&self, frame: &SketchFrame, normal: [f64; 3]) -> Vec<[f64; 2]> {
        let normal = geom::unit(normal).unwrap_or(normal);
        self.rounded
            .iter()
            .filter(|(a, b)| {
                let d = geom::sub(*b, *a);
                let n = geom::norm(d);
                n > 1e-9 && geom::dot(d, normal).abs() > (1.0 - 1e-6) * n
            })
            .map(|(a, _)| geom::to_sketch(frame, *a))
            .collect()
    }
}

/// Whether region `r` of an extrusion's sketch is a corner it took with the
/// regions `taken`, beyond another curve of the sketch, that a later fillet
/// rounded: filled again in a cut, taken away from an addition
/// (mitcad#7117). An edge a later fillet rounded (`rounded`, seen along the
/// extrusion) stands where two curves of `r` meet, both of which bound the
/// taken regions too but none of those at that point. For a cut, along the
/// curve between `r` and one of them it has no wall of its own (`walls`, the
/// points beside its walls), which it would have had it stopped there; None
/// for an addition.
fn rounded_corner(
    r: &Region,
    taken: &[&Region],
    rounded: &[[f64; 2]],
    walls: Option<&[[f64; 2]]>,
) -> bool {
    let tolerance = refs::geometric_tolerance();
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) <= tolerance;
    let curve = |s: &mitcad_model::profile::ProfileSegment| s.key.curve.to_string();
    let segments = |r: &Region| -> Vec<mitcad_model::profile::ProfileSegment> {
        r.profile
            .loops
            .iter()
            .flat_map(|l| l.segments.iter().cloned())
            .collect()
    };
    let own = segments(r);
    let theirs: Vec<_> = taken.iter().flat_map(|t| segments(t)).collect();
    let ends = |s: &mitcad_model::profile::ProfileSegment| segment_ends(&s.geometry);
    // Its curves that run on along a taken region.
    let goes_on =
        |s: &mitcad_model::profile::ProfileSegment| theirs.iter().any(|t| curve(t) == curve(s));
    let corner = rounded.iter().any(|&p| {
        let meeting: Vec<_> = own
            .iter()
            .filter(|s| ends(s).is_some_and(|(a, b)| near(a, p) || near(b, p)))
            .collect();
        matches!(meeting[..], [a, b] if curve(a) != curve(b) && goes_on(a) && goes_on(b))
            && !theirs
                .iter()
                .any(|t| ends(t).is_some_and(|(a, b)| near(a, p) || near(b, p)))
    });
    // The pieces of curves between it and a taken region: the same ends, on
    // the same curve.
    let between: Vec<_> = own
        .iter()
        .filter(|s| {
            theirs.iter().any(|t| {
                curve(t) == curve(s)
                    && ends(t).zip(ends(s)).is_some_and(|((a, b), (c, d))| {
                        near(a, c) && near(b, d) || near(a, d) && near(b, c)
                    })
            })
        })
        .collect();
    let walled = |s: &mitcad_model::profile::ProfileSegment, walls: &[[f64; 2]]| {
        s.geometry
            .sample()
            .windows(2)
            .any(|w| walls.iter().any(|&p| edge_distance(w[0], w[1], p) < 0.15))
    };
    corner
        && !between.is_empty()
        && walls
            .is_none_or(|walls| !walls.is_empty() && !between.into_iter().any(|s| walled(s, walls)))
}

/// Whether a cut emptied a region: of its points with material before it
/// (`before`), and there are some, fewer than half keep it (`after`).
fn emptied(before: &[bool], after: &[bool]) -> bool {
    let with = before.iter().filter(|b| **b).count();
    let kept = before.iter().zip(after).filter(|(b, a)| **b && **a).count();
    with > 0 && kept * 2 < with
}

impl LaterRemovals {
    /// Whether nothing after the cut empties material.
    pub fn none(&self) -> bool {
        !self.anywhere && self.cuts.is_empty()
    }
}

/// Profile regions of one sketch to try together.
#[derive(Debug, Clone, Default)]
pub struct RegionSet {
    pub keys: Vec<String>,
    pub guess: bool,
    /// Their total area, mm².
    area: f64,
    /// Each region's centroid (sketch mm) and area.
    parts: Vec<([f64; 2], f64)>,
    /// Regions found by probing a history state: the side of the sketch
    /// plane (±1 along its normal) where the state changes their material,
    /// and the state's volume change (mm³).
    probe: Option<(f64, f64)>,
    /// The one set the dump's measured profiles make up with a union of
    /// regions: tried before the sets found without the measures.
    measured: bool,
    /// The decoded profile loops selected these regions exactly
    /// ([`crate::profiles::mapped`], mitcad#186): a set of any other origin
    /// is not read.
    pub(crate) exact: bool,
    /// The decoded profile loops selected these regions, not exactly but
    /// only because a loop older than its sketch's last edit was closed
    /// with lines where the curves the sketch no longer has were
    /// ([`crate::profiles::mapped_with`], mitcad#4267): inferred.
    pub(crate) inferred: bool,
    /// Of `keys`, the slivers narrower than the import's tolerance among
    /// wider regions that the decoded loops chose (mitcad#4069).
    slivers: Vec<String>,
    /// The side of the sketch plane (±1 along its normal) where the stored
    /// bodies show the regions' material changed, where the material test
    /// found more evidence on it than on the other ([`Importer::filled_set`]):
    /// the set's extrusion goes that way (mitcad#2930).
    pub(crate) side: Option<f64>,
}

impl RegionSet {
    /// The set, then where it has slivers among wider regions the set
    /// without them (mitcad#4069): a sliver between two chosen regions
    /// joins them, one beside a chosen region only adds a wall thinner than
    /// the tolerance to it; the history tells which. Both are the decoded
    /// loops' choice, or both the probe's (mitcad#5500). Where both come
    /// within the tolerance, the one with the state's face counts is taken:
    /// the set with them is held while the set without them is tried
    /// (`sliver_free_after` in `lib.rs`, mitcad#5206).
    pub(crate) fn variants(self) -> Vec<RegionSet> {
        if self.slivers.is_empty() {
            return vec![self];
        }
        let keep: Vec<bool> = self
            .keys
            .iter()
            .map(|k| !self.slivers.contains(k))
            .collect();
        let mut without = self.clone();
        without.keys = self
            .keys
            .iter()
            .zip(&keep)
            .filter(|(_, k)| **k)
            .map(|(key, _)| key.clone())
            .collect();
        without.parts = self
            .parts
            .iter()
            .zip(&keep)
            .filter(|(_, k)| **k)
            .map(|(part, _)| *part)
            .collect();
        without.area = without.parts.iter().map(|(_, a)| a).sum();
        without.slivers = Vec::new();
        vec![self, without]
    }

    /// [`RegionSet::variants`], and between the two, where `kept` names
    /// some of the set's slivers but not all, the set with only those
    /// slivers ([`slivers_by_area`], mitcad#5944): a probed set can hold
    /// slivers the file's profile left out and one it took, which neither
    /// the set with all its slivers nor the set without any of them is.
    pub(crate) fn variants_keeping(self, kept: Option<&[String]>) -> Vec<RegionSet> {
        let kept: Vec<String> = kept
            .unwrap_or_default()
            .iter()
            .filter(|k| self.slivers.contains(k))
            .cloned()
            .collect();
        if kept.is_empty() || kept.len() == self.slivers.len() {
            return self.variants();
        }
        let keep: Vec<bool> = self
            .keys
            .iter()
            .map(|k| !self.slivers.contains(k) || kept.contains(k))
            .collect();
        let mut partial = self.clone();
        partial.keys = self
            .keys
            .iter()
            .zip(&keep)
            .filter(|(_, k)| **k)
            .map(|(key, _)| key.clone())
            .collect();
        partial.parts = self
            .parts
            .iter()
            .zip(&keep)
            .filter(|(_, k)| **k)
            .map(|(part, _)| *part)
            .collect();
        partial.area = partial.parts.iter().map(|(_, a)| a).sum();
        partial.slivers = Vec::new();
        let mut sets = self.variants();
        sets.insert(1, partial);
        sets
    }

    /// Whether a one-angle revolve of the set about a line of the sketch
    /// plane (through `a` along the unit `d`) takes the file's angle
    /// negated (mitcad#4648). The file turns its positive angle so that the
    /// profile moves toward the sketch's normal; MitCad turns a positive
    /// angle by the right hand rule about `d`, which moves a region on the
    /// left of the line (seen from the normal) toward the normal. So
    /// regions on the left take the angle as it is (`false`), regions on
    /// the right its negation (`true`); `None` when a region's centroid
    /// lies on the line or the regions lie on both sides.
    pub(crate) fn negated_turn(&self, a: [f64; 2], d: [f64; 2]) -> Option<bool> {
        let mut side = None;
        for (c, _) in &self.parts {
            let left = d[0] * (c[1] - a[1]) - d[1] * (c[0] - a[0]);
            if left.abs() < 1e-6 {
                return None;
            }
            let negated = left < 0.0;
            if side.is_some_and(|s| s != negated) {
                return None;
            }
            side = Some(negated);
        }
        side
    }

    /// [`Self::negated_turn`] about a line anywhere in space (mitcad#4779):
    /// through `origin` along `direction` (model millimetres, the sketch
    /// `frame`'s coordinates). MitCad's right hand turn about the line
    /// moves a region's centroid `c` along `direction × (c − origin)`; where
    /// that points toward the sketch's normal the file's angle is taken as
    /// it is (`false`), away from it negated (`true`). For a line of the
    /// sketch plane this is [`Self::negated_turn`]'s side of the line.
    /// `None` when a centroid's motion lies in the plane (within 1e-6 mm per
    /// radian), the regions disagree or the direction is zero.
    pub(crate) fn negated_turn_about(
        &self,
        frame: &mitcad_model::SketchFrame,
        origin: [f64; 3],
        direction: [f64; 3],
    ) -> Option<bool> {
        let v = geom::unit(direction)?;
        let n = geom::unit(geom::normal(frame))?;
        let mut side = None;
        for (c, _) in &self.parts {
            let r = geom::sub(frame.point(*c), origin);
            let toward = geom::dot(n, geom::cross(v, r));
            if toward.abs() < 1e-6 {
                return None;
            }
            let negated = toward < 0.0;
            if side.is_some_and(|s| s != negated) {
                return None;
            }
            side = Some(negated);
        }
        side
    }

    /// The volume of a turn by `angle` about a line of the sketch plane
    /// (Pappus), mm³; the line through `a` along the unit `d`.
    fn turned(&self, a: [f64; 2], d: [f64; 2], angle: f64) -> f64 {
        self.parts
            .iter()
            .map(|(c, area)| {
                let r = ((c[0] - a[0]) * d[1] - (c[1] - a[1]) * d[0]).abs();
                area * r * angle.abs()
            })
            .sum()
    }
}

/// Replaces every string `from` in a JSON value by `to`.
fn replace_text(v: &mut Value, from: &str, to: &str) {
    match v {
        Value::String(s) if s == from => *s = to.to_owned(),
        Value::Array(a) => a.iter_mut().for_each(|x| replace_text(x, from, to)),
        Value::Object(m) => m.values_mut().for_each(|x| replace_text(x, from, to)),
        _ => {}
    }
}

/// What an imported sketch's solve is checked against: the file's
/// positions (points of reference curves within [`REFERENCE_SLACK`] when
/// they are free) and, within the geometric tolerance, the regions the
/// file's numbers bound with `entities`.
struct SketchCheck<'a> {
    unlocked: bool,
    positions: &'a [(u32, [f64; 2])],
    reference_points: &'a std::collections::HashSet<u32>,
    entities: &'a [Value],
    /// Where the results of the derived offsets kept meet
    /// ([`offset_joints::joints`]): measured from the solved curves.
    joints: &'a [offset_joints::Joint],
}

impl SketchCheck<'_> {
    /// How far a solve of `def` is from the file's positions, mm, and
    /// whether it is the file's sketch: within [`SKETCH_TOLERANCE`], or
    /// within the import's geometric tolerance where the regions its active
    /// constraints bound stay the file's (mitcad#224, mitcad#396: the linked
    /// curves the replay's edges give and the file's rounded numbers differ
    /// by micrometres). Linked curves the file keeps inconsistent among
    /// themselves (an arc's end off its circle by a few hundredths of a
    /// millimetre) can only be held together by moving their points a
    /// little.
    fn within(&self, output: Option<&SketchOutput>, def: &Value) -> (f64, bool) {
        let error = output.map_or(f64::INFINITY, |o| {
            // The joints of derived offsets' results by how far the file's
            // points lie from the solved curves there (mitcad#5533).
            if !self.joints.is_empty() {
                let slack = self
                    .unlocked
                    .then_some((self.reference_points, REFERENCE_SLACK));
                return offset_joints::error(
                    self.positions,
                    &o.solved.points,
                    &o.solved.curves,
                    self.joints,
                    slack,
                );
            }
            if self.unlocked {
                sketch::position_error_slack(
                    self.positions,
                    &o.solved.points,
                    self.reference_points,
                    REFERENCE_SLACK,
                )
            } else {
                position_error(self.positions, &o.solved.points)
            }
        });
        let constraints: Vec<Value> = def["constraints"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter(|v| inactive::is_active(v))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let within = error <= SKETCH_TOLERANCE
            || error <= refs::geometric_tolerance()
                && output.is_some_and(|o| {
                    linked::regions_kept(self.entities, &constraints, &o.solved.points)
                        || linked::regions_kept_by_curves(
                            self.entities,
                            &constraints,
                            &o.solved.curves,
                        )
                });
        (error, within)
    }
}

/// Traces the point of an imported sketch's solve that moved most from the
/// file's position and what holds it.
fn trace_worst(def: &Value, positions: &[(u32, [f64; 2])], output: Option<&SketchOutput>) {
    let Some(o) = output else {
        return;
    };
    let worst = positions
        .iter()
        .filter_map(|(n, at)| {
            let s = o.solved.points.get(&mitcad_model::EntityUid(*n))?;
            Some((*n, *at, *s, (s[0] - at[0]).hypot(s[1] - at[1])))
        })
        .max_by(|a, b| a.3.total_cmp(&b.3));
    let Some((n, at, s, d)) = worst else {
        return;
    };
    eprintln!("import:   moved most: p{n} {at:?} -> {s:?} ({d:.3e})");
    let key = format!("\"p{n}\"");
    let items = def["constraints"]
        .as_array()
        .into_iter()
        .chain(def["dimensions"].as_array())
        .flatten();
    for v in items {
        if v.to_string().contains(&key) {
            eprintln!("import:     {v}");
        }
    }
}

/// The sketch's frame: `model_frame` (sketch → model), else `origin`,
/// `xDirection`, `yDirection`.
fn sketch_frame(detail: &SketchDetail) -> Option<SketchFrame> {
    let frame = if let Some(m) = detail.model_frame.as_ref().and_then(|f| f.sketch_to_model) {
        geom::frame_of(&m)?
    } else {
        let (o, x, y) = (detail.origin?, detail.x_direction?, detail.y_direction?);
        let m = [
            [x[0], y[0], 0.0, o[0]],
            [x[1], y[1], 0.0, o[1]],
            [x[2], y[2], 0.0, o[2]],
            [0.0, 0.0, 0.0, 1.0],
        ];
        geom::frame_of(&m)?
    };
    // The sketch lies where its points do (mitcad#169).
    let height = mm(plane_height(detail));
    if height == 0.0 {
        return Some(frame);
    }
    Some(SketchFrame {
        origin: geom::add(frame.origin, geom::scale(geom::normal(&frame), height)),
        ..frame
    })
}

/// The height (cm, along the normal of its stored frame) at which most of
/// a sketch's points lie, where that is not the frame's plane: a sketch
/// on a face can keep its points at the face's height in its own
/// coordinates while its frame lies in a parallel plane through the
/// origin (a sketch on a body's top face 1.6 mm up, whose extrusion of 10
/// mm starts from the face: the file's body reaches 11.6 mm). The points
/// are taken in the sketch's plane (their x and y), so the frame moves to
/// their height. 0 when more than half of the points do not share one.
fn plane_height(detail: &SketchDetail) -> f64 {
    const SAME: f64 = 1e-7;
    let mut heights: Vec<f64> = detail
        .points
        .iter()
        .flatten()
        .filter_map(|p| p.xyz.map(|at| at[2]))
        .collect();
    heights.sort_by(f64::total_cmp);
    let (mut best, mut count, mut start) = (0.0, 0, 0);
    for i in 0..heights.len() {
        while heights[i] - heights[start] > SAME {
            start += 1;
        }
        if i + 1 - start > count {
            count = i + 1 - start;
            best = heights[start];
        }
    }
    if 2 * count > heights.len() && best.abs() > SAME {
        best
    } else {
        0.0
    }
}

/// The model X axis, or Y when the normal is along X.
fn default_x(normal: [f64; 3]) -> [f64; 3] {
    let x = if normal[0].abs() > 1.0 - 1e-9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    geom::unit(geom::sub(x, geom::scale(normal, geom::dot(x, normal)))).unwrap_or(x)
}

/// The regions of a sketch to choose among by the stored bodies: its
/// regions, then the pieces the edges of the face it lies on cut out of an
/// area of its own curves (`earlier`, kept by the sketch since
/// mitcad#2197), each with the index of the area it lies in. A sketch's
/// own area is one region whatever the face's edges cross it, as the
/// user's sketches keep it; a reference to a piece still means that piece
/// ([`SketchOutput::found`]), so an imported extrusion can keep the file's
/// own region, closed by the face's edge, where it does not take the whole
/// area (mitcad#2930: a bar end's trim, an arc ending on the bar's end
/// edge, cut the sliver between them; the whole area reaches past it).
fn with_face_pieces(regions: &[Region], pieces: &[Region]) -> (Vec<Region>, Vec<Option<usize>>) {
    let mut out = regions.to_vec();
    let mut parent = vec![None; regions.len()];
    if pieces.is_empty() {
        return (out, parent);
    }
    let inside = |r: &Region, p: [f64; 2]| {
        in_polygon(&r.outline, p) && !r.holes.iter().any(|h| in_polygon(h, p))
    };
    for (piece, at) in pieces.iter().zip(interior_points(pieces)) {
        let Some(p) = at else {
            continue;
        };
        if let Some(r) = regions.iter().position(|r| inside(r, p)) {
            out.push(piece.clone());
            parent.push(Some(r));
        }
    }
    (out, parent)
}

/// Whether a point is inside a polygon (even-odd rule).
/// `p` turned by `angle` (radians, right-handed) about the axis through
/// `origin` along the unit `axis`.
fn rotated(p: [f64; 3], origin: [f64; 3], axis: [f64; 3], angle: f64) -> [f64; 3] {
    let v: [f64; 3] = std::array::from_fn(|k| p[k] - origin[k]);
    let (sin, cos) = angle.sin_cos();
    let cross = [
        axis[1] * v[2] - axis[2] * v[1],
        axis[2] * v[0] - axis[0] * v[2],
        axis[0] * v[1] - axis[1] * v[0],
    ];
    let along = axis[0] * v[0] + axis[1] * v[1] + axis[2] * v[2];
    std::array::from_fn(|k| origin[k] + v[k] * cos + cross[k] * sin + axis[k] * along * (1.0 - cos))
}

/// A sketch region's outline and holes (sketch coordinates, mm).
type Shape<'a> = (&'a [[f64; 2]], &'a [Vec<[f64; 2]>]);

/// How far a chord of [`fine_loops`] may stray from its arc (mm): well within
/// the 0.1 mm a cut's wall point lies off its wall.
const FINE: f64 = 0.01;

/// A region's loops (its outer one, then its holes; sketch coordinates, mm)
/// for points close beside its curves: its arcs in chords that stray at most
/// [`FINE`] from them. The outline a region keeps strays further (mitcad#7117:
/// a cut's wall point 0.1 mm inside a 237.5 mm arc lay beyond the arc's
/// chord, in the region outside it, which the cut then took too). Where a
/// loop has another curve, or none are kept, the outlines the region keeps.
fn fine_loops(r: &Region) -> Vec<Vec<[f64; 2]>> {
    use mitcad_model::profile::SegmentGeometry as G;
    let kept = || {
        std::iter::once(&r.outline)
            .chain(&r.holes)
            .cloned()
            .collect::<Vec<_>>()
    };
    if r.profile.loops.len() != 1 + r.holes.len() {
        return kept();
    }
    let mut out = Vec::with_capacity(r.profile.loops.len());
    for l in &r.profile.loops {
        let mut points: Vec<[f64; 2]> = Vec::new();
        for (s, reversed) in l.segments.iter().zip(l.reversed()) {
            let (centre, radius, start, sweep) = match &s.geometry {
                G::Line { start, end } => {
                    points.push(if reversed { *end } else { *start });
                    continue;
                }
                G::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                } => {
                    let sweep = if end_angle <= start_angle {
                        end_angle + std::f64::consts::TAU - start_angle
                    } else {
                        end_angle - start_angle
                    };
                    (*center, *radius, *start_angle, sweep)
                }
                G::Circle { center, radius, .. } => (*center, *radius, 0.0, std::f64::consts::TAU),
                _ => return kept(),
            };
            let half = (1.0 - (FINE / radius.abs().max(FINE)).min(1.0)).acos();
            let steps = (sweep / (2.0 * half)).ceil().clamp(8.0, 65536.0) as usize;
            points.extend((0..steps).map(|k| {
                let k = if reversed { steps - k } else { k };
                let t = start + sweep * k as f64 / steps as f64;
                [centre[0] + radius * t.cos(), centre[1] + radius * t.sin()]
            }));
        }
        out.push(points);
    }
    out
}

/// Whether `p` lies in the region of `loops` ([`fine_loops`]): inside its
/// outer loop and none of its holes.
fn in_loops(loops: &[Vec<[f64; 2]>], p: [f64; 2]) -> bool {
    loops.split_first().is_some_and(|(outer, holes)| {
        in_polygon(outer, p) && !holes.iter().any(|h| in_polygon(h, p))
    })
}

/// The regions just across the boundary nearest to `p` from the region `p`
/// lies in (sketch coordinates, mm), where that boundary is as near as a
/// cut's wall point lies to its wall (0.1 mm).
fn across_a_wall(regions: &[Shape], p: [f64; 2]) -> Vec<usize> {
    const WALL_STEP: f64 = 0.1;
    let holds = |(outline, holes): &Shape, p: [f64; 2]| {
        in_polygon(outline, p) && !holes.iter().any(|h| in_polygon(h, p))
    };
    let mut out = Vec::new();
    for (outline, holes) in regions.iter().filter(|r| holds(r, p)) {
        let mut nearest: Option<(f64, [f64; 2])> = None;
        for ring in std::iter::once(*outline).chain(holes.iter().map(Vec::as_slice)) {
            for (k, &a) in ring.iter().enumerate() {
                let b = ring[(k + 1) % ring.len()];
                let d = [b[0] - a[0], b[1] - a[1]];
                let len2 = d[0] * d[0] + d[1] * d[1];
                let t = if len2 > 0.0 {
                    (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let foot = [a[0] + t * d[0], a[1] + t * d[1]];
                let off = (foot[0] - p[0]).hypot(foot[1] - p[1]);
                if nearest.is_none_or(|(o, _)| off < o) {
                    nearest = Some((off, foot));
                }
            }
        }
        let Some((_, foot)) = nearest.filter(|(off, _)| *off < 1.5 * WALL_STEP) else {
            continue;
        };
        let q = [2.0 * foot[0] - p[0], 2.0 * foot[1] - p[1]];
        out.extend((0..regions.len()).filter(|&i| holds(&regions[i], q) && !holds(&regions[i], p)));
    }
    out
}

fn in_polygon(polygon: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut inside = false;
    let n = polygon.len();
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// The kind of a profile segment's curve, as the trace names it.
fn segment_kind(g: &mitcad_model::profile::SegmentGeometry) -> &'static str {
    use mitcad_model::profile::SegmentGeometry as G;
    match g {
        G::Line { .. } => "line",
        G::Arc { .. } => "arc",
        G::Circle { .. } => "circle",
        G::Ellipse { .. } => "ellipse",
        G::EllipseArc { .. } => "elliptical arc",
        G::BSpline { .. } => "B-spline",
    }
}

/// A profile segment's start and end in its own direction: lines, arcs,
/// elliptical arcs and clamped B-splines; None for a closed curve.
fn segment_ends(g: &mitcad_model::profile::SegmentGeometry) -> Option<([f64; 2], [f64; 2])> {
    use mitcad_model::profile::SegmentGeometry as G;
    let on_ellipse = |c: [f64; 2], a: f64, b: f64, r: f64, t: f64| {
        let (x, y) = (a * t.cos(), b * t.sin());
        let (s, k) = r.sin_cos();
        [c[0] + x * k - y * s, c[1] + x * s + y * k]
    };
    match g {
        G::Line { start, end } => Some((*start, *end)),
        G::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => Some((
            on_ellipse(*center, *radius, *radius, 0.0, *start_angle),
            on_ellipse(*center, *radius, *radius, 0.0, *end_angle),
        )),
        G::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => Some((
            on_ellipse(
                *center,
                *major_radius,
                *minor_radius,
                *rotation,
                *start_angle,
            ),
            on_ellipse(*center, *major_radius, *minor_radius, *rotation, *end_angle),
        )),
        G::BSpline {
            poles, periodic, ..
        } if !periodic => Some((*poles.first()?, *poles.last()?)),
        _ => None,
    }
}

/// How many times a closed polygon winds round `p`, counter-clockwise
/// positive.
fn winding_number(polygon: &[[f64; 2]], p: [f64; 2]) -> i32 {
    let mut winding = 0;
    let n = polygon.len();
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        let left = (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
        if a[1] <= p[1] {
            if b[1] > p[1] && left > 0.0 {
                winding += 1;
            }
        } else if b[1] <= p[1] && left < 0.0 {
            winding -= 1;
        }
    }
    winding
}

/// The box of a polygon: (low corner, high corner).
fn bounds(polygon: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in polygon {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo, hi)
}

/// Where a polygon's edges cross the line at height `y`, sorted.
fn crossings(polygon: &[[f64; 2]], y: f64, out: &mut Vec<f64>) {
    let n = polygon.len();
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if (a[1] > y) != (b[1] > y) {
            out.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
        }
    }
}

/// The regions inside the boundaries the file selected (`_ipt_loops`,
/// mitcad#6194), by index, and whether each boundary is one region whole.
/// The sketch's other curves may cut a selected boundary into any number of
/// regions (a disc across three lines into six), and two boundaries may
/// share some (a disc and a rectangle across its edge, both selected: each
/// region counts once, as the file's extrusion adds their union). None
/// without boundaries, or where the regions inside one do not make up its
/// area (a curve of it is missing in the sketch).
fn regions_in_outlines(profiles: &[Reference], regions: &[Region]) -> Option<(Vec<usize>, bool)> {
    let outlines: Vec<(f64, Vec<Vec<[f64; 2]>>)> = profiles
        .iter()
        .map(|p| match p {
            Reference::Profile(p) => {
                let loops = p.outline.as_ref().filter(|l| !l.is_empty())?;
                let loops = loops
                    .iter()
                    .map(|l| l.iter().map(|q| [mm(q[0]), mm(q[1])]).collect())
                    .collect();
                Some((p.area? * 100.0, loops))
            }
            _ => None,
        })
        .collect::<Option<_>>()?;
    if outlines.is_empty() {
        return None;
    }
    let inside = interior_points(regions);
    let mut chosen: Vec<usize> = Vec::new();
    let mut whole = true;
    for (area, loops) in &outlines {
        // (Even-odd over its loops: a hole's inside is not its.)
        let own: Vec<usize> = (0..regions.len())
            .filter(|&i| {
                inside[i]
                    .is_some_and(|p| loops.iter().filter(|l| in_polygon(l, p)).count() % 2 == 1)
            })
            .collect();
        let sum: f64 = own.iter().map(|&i| regions[i].area).sum();
        if own.is_empty() || (sum - area).abs() > 1e-3 * area.abs().max(1e-6) {
            return None;
        }
        whole &= own.len() == 1;
        for i in own {
            if !chosen.contains(&i) {
                chosen.push(i);
            }
        }
    }
    chosen.sort_unstable();
    Some((chosen, whole))
}

/// A point inside each region: inside its outer outline but not in one of
/// its holes; the centroid when it is, else the middle of the widest
/// stretch of a horizontal scan line inside it; None when the region is
/// too thin to find one. A centroid so near the outline that the chord it is
/// sampled as may put it on the wrong side of its arc gives way to the
/// widest stretch clear of the outline, where there is one (mitcad#6194: the
/// centroid of a quarter of a ring from 23.5 to 28.5 mm lies 0.02 mm inside
/// the inner circle, and between its chord and its arc); so does the middle
/// of a widest stretch (mitcad#7117: a ring from 25 to 39 mm cut open by a
/// web, whose widest stretch just grazed the inner circle, its middle
/// 0.016 mm inside it: the region was read as one of the disc's within).
pub(crate) fn interior_points(regions: &[Region]) -> Vec<Option<[f64; 2]>> {
    regions
        .iter()
        .map(|r| {
            let (lo, hi) = bounds(&r.outline);
            let own = |p: [f64; 2]| {
                in_polygon(&r.outline, p) && !r.holes.iter().any(|h| in_polygon(h, p))
            };
            let clear = |p: [f64; 2]| {
                std::iter::once(&r.outline)
                    .chain(&r.holes)
                    .all(|poly| clear_of_arcs(poly, p))
            };
            let centred = own(r.centroid);
            if centred && clear(r.centroid) {
                return Some(r.centroid);
            }
            // The widest stretch of a scan line inside it.
            let lines = 64;
            let mut best: Option<(f64, [f64; 2])> = None;
            let mut best_clear: Option<(f64, [f64; 2])> = None;
            let mut xs = Vec::new();
            for i in 0..lines {
                let y = lo[1] + (i as f64 + 0.5) / lines as f64 * (hi[1] - lo[1]);
                xs.clear();
                crossings(&r.outline, y, &mut xs);
                for h in &r.holes {
                    crossings(h, y, &mut xs);
                }
                xs.sort_by(f64::total_cmp);
                for w in xs.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    let wider = |than: Option<(f64, [f64; 2])>| {
                        b - a > than.map_or(1e-9, |(width, _)| width)
                    };
                    if !wider(best_clear) {
                        continue;
                    }
                    let p = [(a + b) / 2.0, y];
                    if !own(p) {
                        continue;
                    }
                    if clear(p) {
                        best_clear = Some((b - a, p));
                    }
                    if wider(best) {
                        best = Some((b - a, p));
                    }
                }
            }
            best_clear
                .map(|(_, p)| p)
                .or(centred.then_some(r.centroid))
                .or(best.map(|(_, p)| p))
        })
        .collect()
}

/// Points over a region for [`Importer::filled_set`] (cuts and additions): its interior
/// point and those of a 9 × 9 grid over its bounds that lie inside it (not
/// in its holes).
fn region_samples(r: &Region, interior: Option<[f64; 2]>) -> Vec<[f64; 2]> {
    grid_samples(&r.outline, &r.holes, interior)
}

/// How near a crossing a point is left to the classifier (mm): it may lie on
/// the face crossed, which [`Kernel::points_inside`] takes as outside, within
/// the face's tolerance.
const NEAR_CROSSING: f64 = 1e-3;

/// How far the lines beside a sample's line run from it (mm), in
/// [`inside_both_ways`]: beyond a face's tolerance, so that a line along a
/// face has one beside it outside the material.
const BESIDE: f64 = 2e-3;

/// Whether the points `depths` (mm, none negative) along `direction` (a unit
/// vector) from each of `starts`, and against it, are inside `shape`:
/// `[along, against]`, each depth by depth (the point of depth `d` from
/// start `j` at `d * starts.len() + j`).
///
/// One line through each start, out of the body's box both ways, tells
/// every depth on both sides at once: the lines' crossings with the body's
/// faces are found together ([`Kernel::segments_crossings`], each face set
/// up once), and a point is inside where the next crossing beyond it leaves
/// the material ([`crate::ops::inside_at`]), as the `.f3d` import's probes
/// of regions do. Classifying each point instead cost about a millisecond a
/// point on stored bodies of many faces, the most of the replay's time on
/// such parts (mitcad#2929: a sign's lettering, 3.5 million points over its
/// regions at 20 depths, took three minutes; a bar's cuts 10 s each). One
/// line for both sides crosses each face a sample's line meets once, where
/// a segment each way crossed the face the sample lies on twice: on a
/// stored body whose face holds every outline of a sketch of a thousand
/// curves, each crossing of that face is a classification against all of
/// them (mitcad#4970). The points the crossings leave in doubt
/// ([`inside_on_line`]), or where the lines beside the sample's
/// ([`BESIDE`]) tell otherwise (a sample over the line of a wall, its line
/// along the wall's face), are classified, and so are all where the kernel
/// finds no crossings or no box.
fn inside_both_ways<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    starts: &[[f64; 3]],
    direction: [f64; 3],
    depths: &[f64],
) -> Option<[Vec<bool>; 2]> {
    let n = starts.len();
    if n == 0 || depths.is_empty() {
        return Some([Vec::new(), Vec::new()]);
    }
    let started = std::time::Instant::now();
    let per_way = n * depths.len();
    // The point `at` (depth by depth) of `way` (0 along, 1 against).
    let point = |way: usize, at: usize| {
        let (d, j) = (depths[at / n], at % n);
        geom::add(
            starts[j],
            geom::scale(direction, if way == 0 { d } else { -d }),
        )
    };
    // Every point classified (the caller has traced why).
    let classified = || -> Option<[Vec<bool>; 2]> {
        let points: Vec<[f64; 3]> = (0..2 * per_way)
            .map(|k| point(k / per_way, k % per_way))
            .collect();
        let mut inside =
            crate::timed_step("points classified", || kernel.points_inside(shape, &points)).ok()?;
        if crate::tracing() {
            eprintln!(
                "import:   [{:.2}] {} points classified in {:.2} s",
                crate::trace_clock(),
                points.len(),
                started.elapsed().as_secs_f64()
            );
        }
        if inside.len() != points.len() {
            return None;
        }
        let against = inside.split_off(per_way);
        Some([inside, against])
    };
    let Some(b) = kernel.enclosing_box(shape).ok().flatten() else {
        if crate::tracing() {
            eprintln!("import:   the body has no box: its points are classified");
        }
        return classified();
    };
    // Far enough that each line ends outside the box either way.
    let centre = geom::scale(geom::add(b.min, b.max), 0.5);
    let size = geom::distance(b.min, b.max);
    let deepest = depths.iter().fold(0.0_f64, |m, &d| m.max(d));
    let reaches: Vec<f64> = starts
        .iter()
        .map(|&s| deepest + geom::distance(s, centre) + size + 1.0)
        .collect();
    // Each line, and four beside it across it ([`BESIDE`]): a line along
    // one of the body's faces (a sample over a wall's line) finds the
    // crossings of the faces it meets at the wall's ends as if it ran
    // through the material, where the classifier has its points on the
    // face; the lines beside it on either side of the face differ.
    let Some(across) = geom::unit(geom::cross(
        direction,
        if direction[0].abs() < 0.6 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        },
    )) else {
        return classified();
    };
    let across_too = geom::cross(direction, across);
    let shifts = [
        [0.0; 3],
        geom::scale(across, BESIDE),
        geom::scale(across, -BESIDE),
        geom::scale(across_too, BESIDE),
        geom::scale(across_too, -BESIDE),
    ];
    let segments: Vec<([f64; 3], [f64; 3])> = shifts
        .iter()
        .flat_map(|&shift| {
            starts.iter().zip(&reaches).map(move |(&s, &r)| {
                let middle = geom::add(s, shift);
                (
                    geom::add(middle, geom::scale(direction, -r)),
                    geom::add(middle, geom::scale(direction, r)),
                )
            })
        })
        .collect();
    let crossings = match crate::timed_step("lines crossed", || {
        kernel.segments_crossings(shape, &segments)
    }) {
        Ok(c) if c.len() == segments.len() => c,
        found => {
            if crate::tracing() {
                eprintln!(
                    "import:   [{:.2}] the crossings of {} lines not found ({:?}): their points are classified",
                    crate::trace_clock(),
                    segments.len(),
                    found.err()
                );
            }
            return classified();
        }
    };
    let crossed = started.elapsed().as_secs_f64();
    // The crossings tell where they are whole and the lines beside agree;
    // the points they leave in doubt are classified (together). A start
    // lies `reach` along its line of twice that.
    let mut out = [vec![false; per_way], vec![false; per_way]];
    let mut doubtful: Vec<(usize, usize)> = Vec::new();
    for (way, sign) in [(0, 1.0), (1, -1.0)] {
        for (at, d) in (0..per_way).map(|at| (at, depths[at / n])) {
            let (j, reach) = (at % n, reaches[at % n]);
            let position = reach + sign * d;
            let on = |k: usize| inside_on_line(&crossings[k * n + j], 2.0 * reach, position);
            match on(0).filter(|&inside| (1..shifts.len()).all(|k| on(k) == Some(inside))) {
                Some(inside) => out[way][at] = inside,
                None => doubtful.push((way, at)),
            }
        }
    }
    if !doubtful.is_empty() {
        let points: Vec<[f64; 3]> = doubtful.iter().map(|&(way, at)| point(way, at)).collect();
        let classes =
            crate::timed_step("points classified", || kernel.points_inside(shape, &points)).ok()?;
        for (&(way, at), inside) in doubtful.iter().zip(classes) {
            out[way][at] = inside;
        }
    }
    if crate::tracing() {
        eprintln!(
            "import:   [{:.2}] {} lines crossed in {crossed:.2} s, {} of {} points classified, {:.2} s in all",
            crate::trace_clock(),
            segments.len(),
            doubtful.len(),
            2 * per_way,
            started.elapsed().as_secs_f64()
        );
    }
    Some(out)
}

/// Whether the point `position` mm along a line of `length` mm, which
/// starts and ends outside the body, is inside the body its `crossings`
/// (fractions of the way, entering or not) cross: the next crossing beyond
/// it leaves the material. None where the crossings leave it in doubt, for
/// the classifier: they do not start entering, take turns entering and
/// leaving, and end leaving (a crossing missed or found twice, where the
/// line runs along a face or through an edge), or the point lies within
/// [`NEAR_CROSSING`] of one (on a face, or nearly).
fn inside_on_line(crossings: &[(f64, bool)], length: f64, position: f64) -> Option<bool> {
    let in_turns = crossings.first().is_none_or(|(_, entering)| *entering)
        && crossings.windows(2).all(|w| w[0].1 != w[1].1)
        && crossings.last().is_none_or(|(_, entering)| !entering);
    let t = position / length;
    let near = crossings
        .iter()
        .any(|(at, _)| ((at - t) * length).abs() <= NEAR_CROSSING);
    (in_turns && !near).then(|| crate::ops::inside_at(crossings, t))
}

/// How far a grid sample keeps from a region's outline and holes (mm).
const OFF_OUTLINE: f64 = 1e-4;

/// [`region_samples`] of an outline and its holes. A grid point on the
/// outline (within [`OFF_OUTLINE`]) is left out: the bodies' faces along
/// the region's edges pass through it, and a point on a face counts as
/// outside the body (mitcad#2930: a sprocket's 0.14 mm sliver between a
/// tooth flank and a circle, whose box's diagonal is the flank, had six
/// of its seven grid points on the stored flank face; read as emptied, the
/// cut took it and dented every flank).
fn grid_samples(
    outline: &[[f64; 2]],
    holes: &[Vec<[f64; 2]>],
    interior: Option<[f64; 2]>,
) -> Vec<[f64; 2]> {
    let (lo, hi) = bounds(outline);
    let own = |p: [f64; 2]| {
        in_polygon(outline, p)
            && !holes.iter().any(|h| in_polygon(h, p))
            && std::iter::once(outline)
                .chain(holes.iter().map(Vec::as_slice))
                .all(|poly| polygon_distance(poly, p) > OFF_OUTLINE)
    };
    let n = 9;
    let mut out: Vec<[f64; 2]> = interior.into_iter().collect();
    for i in 0..n {
        for j in 0..n {
            let p = [
                lo[0] + (i as f64 + 0.5) / n as f64 * (hi[0] - lo[0]),
                lo[1] + (j as f64 + 0.5) / n as f64 * (hi[1] - lo[1]),
            ];
            if own(p) {
                out.push(p);
            }
        }
    }
    out
}

/// Points over a cut's region for [`Importer::cut_takes_material`]: its
/// [`grid_samples`] off its sampled outline and holes by more than a chord
/// strays from its arc (72 chords a turn: 0.022 of the chord, which is no
/// longer than the region's box's diagonal), so that each lies inside the
/// region its curves bound, not only inside the polygon they are sampled
/// as.
fn tool_samples(
    outline: &[[f64; 2]],
    holes: &[Vec<[f64; 2]>],
    interior: Option<[f64; 2]>,
) -> Vec<[f64; 2]> {
    let (lo, hi) = bounds(outline);
    let margin = (0.025 * (hi[0] - lo[0]).hypot(hi[1] - lo[1])).max(0.01);
    grid_samples(outline, holes, interior)
        .into_iter()
        .filter(|&p| {
            std::iter::once(outline)
                .chain(holes.iter().map(Vec::as_slice))
                .all(|poly| polygon_distance(poly, p) > margin)
        })
        .collect()
}

/// Whether a cut clearly takes material ([`Importer::cut_takes_material`]):
/// of its regions' `(area, points, points in the material)`, cut `reach`
/// mm deep, at least four points in the material, the volume they stand
/// for at least a quarter of the cut's (of the regions with points), and
/// more than ten times what leaves bodies of `volume` mm³ the same
/// ([`crate::history::EXACT`]).
fn takes_material(regions: &[(f64, usize, usize)], reach: f64, volume: f64) -> bool {
    let (mut taken, mut tool, mut hits) = (0.0, 0.0, 0);
    for &(area, points, inside) in regions.iter().filter(|r| r.1 > 0) {
        tool += area * reach;
        taken += inside as f64 / points as f64 * area * reach;
        hits += inside;
    }
    hits >= 4 && taken * 4.0 >= tool && taken > 10.0 * crate::history::EXACT * volume.abs()
}

/// The distance from a point to a closed polygon's edges.
fn polygon_distance(polygon: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let n = polygon.len();
    (0..n)
        .map(|i| edge_distance(polygon[i], polygon[(i + 1) % n], p))
        .fold(f64::INFINITY, f64::min)
}

/// The distance from a point to the segment from `a` to `b`.
fn edge_distance(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if len2 > 0.0 {
        ((ap[0] * ab[0] + ap[1] * ab[1]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (ap[0] - t * ab[0]).hypot(ap[1] - t * ab[1])
}

/// Whether a point is farther from each edge of a sampled outline than the
/// arc the edge may be a chord of strays from it (0.022 of the chord, as
/// [`tool_samples`]).
fn clear_of_arcs(polygon: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = polygon.len();
    (0..n).all(|i| {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        edge_distance(a, b, p) > 0.022 * (b[0] - a[0]).hypot(b[1] - a[1])
    })
}

/// Calls `f` with each set of `k` of `n` indices, in lexicographic order,
/// at most `limit` times.
pub(crate) fn combinations(n: usize, k: usize, limit: usize, f: &mut dyn FnMut(&[usize])) {
    if k == 0 || k > n {
        return;
    }
    let mut c: Vec<usize> = (0..k).collect();
    let mut count = 0;
    loop {
        f(&c);
        count += 1;
        if count >= limit {
            return;
        }
        // Next combination.
        let mut i = k;
        loop {
            if i == 0 {
                return;
            }
            i -= 1;
            if c[i] < n - k + i {
                break;
            }
            if i == 0 {
                return;
            }
        }
        if c[i] >= n - k + i {
            return;
        }
        c[i] += 1;
        for j in i + 1..k {
            c[j] = c[j - 1] + 1;
        }
    }
}

/// The dropped items, counted by reason.
fn summarize(dropped: &[String]) -> String {
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for d in dropped {
        let reason = d.split_once(": ").map_or(d.as_str(), |(_, r)| r).to_owned();
        *counts.entry(reason).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(r, n)| format!("{n} × {r}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Extra fields of an edge set the IR does not model.
trait OtherRef {
    fn other_ref(&self, key: &str) -> Option<Reference>;
}

impl OtherRef for EdgeSet {
    fn other_ref(&self, key: &str) -> Option<Reference> {
        let v = self.other.get(key)?.as_object()?.clone();
        Some(Reference::from_map(v))
    }
}

/// Whether `after` holds each of `current` (within
/// [`crate::history::EXACT`], whatever its faces; each once) and solids
/// more (mitcad#4300).
fn only_adds(current: &[Sig], after: &[Sig]) -> bool {
    if after.len() <= current.len() {
        return false;
    }
    let mut used = vec![false; after.len()];
    current.iter().all(|sig| {
        let found =
            (0..after.len()).find(|&j| !used[j] && after[j].distance(sig) <= crate::history::EXACT);
        if let Some(j) = found {
            used[j] = true;
        }
        found.is_some()
    })
}

/// Of the regions an addition fills (`made`), the areas the face's edges
/// cut into pieces (`parent`: each piece's area) of which one, probed
/// (`probed`: a point inside it found), the stored bodies leave empty on
/// every side (`sides`: each side's filled regions) while another is
/// filled: the replay takes their filled pieces instead (an area kept
/// whole extrudes the empty piece too). None where `applies` is false (a
/// cut, or an item after which material may be emptied).
pub(crate) fn areas_with_empty_pieces(
    made: &[usize],
    parent: &[Option<usize>],
    probed: impl Fn(usize) -> bool,
    sides: &[(usize, Vec<usize>)],
    applies: bool,
) -> Vec<usize> {
    if !applies {
        return Vec::new();
    }
    let empty = |p: usize| probed(p) && !sides.iter().any(|(_, m)| m.contains(&p));
    made.iter()
        .copied()
        .filter(|&a| {
            let pieces: Vec<usize> = (0..parent.len())
                .filter(|&p| parent[p] == Some(a))
                .collect();
            pieces.iter().any(|&p| empty(p)) && pieces.iter().any(|p| made.contains(p))
        })
        .collect()
}

/// The regions of an addition's own loop (of `count` regions, `in_loop`)
/// that were probed (`probed`: a point inside them was found) and that no
/// side's filled regions in `sides` contain: the stored bodies leave them
/// empty on both sides. None unless `applies` (an addition after which
/// nothing empties material, mitcad#2930).
pub(crate) fn loop_regions_left_empty(
    count: usize,
    in_loop: &dyn Fn(usize) -> bool,
    probed: impl Fn(usize) -> bool,
    sides: &[(usize, Vec<usize>)],
    applies: bool,
) -> Vec<usize> {
    if !applies {
        return Vec::new();
    }
    (0..count)
        .filter(|&i| in_loop(i) && probed(i) && !sides.iter().any(|(_, m)| m.contains(&i)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// mitcad#6282: a ring of 16 to 19 mm radius, 2.9 mm high, joined to an
    /// adapter it touches along an arc only: the state adds the whole ring.
    /// A ring that reaches into the adapter adds less.
    #[test]
    fn a_join_that_adds_its_whole_prism_lies_outside_its_body() {
        let ring = std::f64::consts::PI * (19.0f64.powi(2) - 16.0f64.powi(2)) * 2.9;
        assert!(adds_whole_prism(956.614_98, ring));
        assert!(!adds_whole_prism(956.614_98 - 1.0, ring));
        assert!(!adds_whole_prism(-ring, ring));
        assert!(!adds_whole_prism(0.0, 0.0));
    }

    #[test]
    fn a_state_that_keeps_every_body_and_adds_some_only_adds() {
        // A cut's part whose state keeps the sheet (its faces split
        // otherwise) and its tool as bodies of their own (mitcad#4300).
        let sig = |volume: f64, x: f64, faces: usize| Sig {
            volume,
            area: volume * 2.0,
            center: [x, 0.0, 0.0],
            faces,
        };
        let sheet = sig(5519.2, 80.0, 48);
        let plate = sig(12264.1, 80.0, 35);
        let tool = sig(102.7, 5.0, 3);
        let current = [sheet, plate];
        assert!(only_adds(
            &current,
            &[plate, sig(5519.2, 80.0, 40), tool, tool]
        ));
        // Not where a body changed (a cut that splits or takes material),
        // nor without bodies more.
        assert!(!only_adds(&current, &[sheet, sig(5491.5, 80.0, 43), tool]));
        assert!(!only_adds(&current, &[sheet, plate]));
        assert!(!only_adds(&current, &[sheet, tool, tool]));
    }

    #[test]
    fn grid_samples_keep_off_the_regions_outline() {
        // A triangle whose long side runs from (0, 0) to (9, 9) (its box's
        // diagonal, on which the grid's i == j points fall) and whose third
        // corner lies below it.
        let sliver = vec![[0.0, 0.0], [6.0, 2.0], [9.0, 9.0]];
        let samples = grid_samples(&sliver, &[], None);
        assert!(!samples.is_empty());
        for p in &samples {
            assert!((p[0] - p[1]).abs() > 1e-6, "{p:?} lies on the chord");
            assert!(in_polygon(&sliver, *p));
        }
        // The interior point stays as given.
        assert_eq!(grid_samples(&sliver, &[], Some([5.0, 3.5]))[0], [5.0, 3.5]);
        assert!(polygon_distance(&sliver, [4.5, 4.5]) < 1e-12);
        assert!(
            (polygon_distance(&[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0]], [1.0, -1.0]) - 1.0).abs()
                < 1e-12
        );
    }

    /// A revolved cut's region (mitcad#2930).
    #[test]
    fn a_region_is_emptied_where_most_of_its_material_is_gone() {
        let (t, f) = (true, false);
        // Turned off the face it lies on, half of its points were in air.
        assert!(emptied(&[t, f, t, f], &[f, f, f, f]));
        assert!(emptied(&[t, t, t, f], &[t, f, f, f]));
        // Half or more of it kept, or nothing there before.
        assert!(!emptied(&[t, t, f, f], &[t, f, f, f]));
        assert!(!emptied(&[t, t, t, t], &[t, t, t, t]));
        assert!(!emptied(&[f, f, f, f], &[f, f, f, f]));
        // Material a later item added is none of what was there.
        assert!(emptied(&[t, f], &[f, t]));
    }

    /// The regions of `curves`, numbered from 1.
    fn regions_of(curves: Vec<mitcad_model::sketch::geometry::Curve2>) -> Vec<Region> {
        use mitcad_model::EntityUid;
        use mitcad_model::sketch::regions::{RegionCurve, regions};
        let curves: Vec<RegionCurve> = curves
            .into_iter()
            .zip(1..)
            .map(|(c, id)| RegionCurve::new(EntityUid(id), c))
            .collect();
        regions(&curves)
    }

    fn circle_of(radius: f64) -> mitcad_model::sketch::geometry::Curve2 {
        mitcad_model::sketch::geometry::Curve2::Circle {
            center: [0.0, 0.0],
            radius,
            start: 0.0,
        }
    }

    fn line_of(a: [f64; 2], b: [f64; 2]) -> mitcad_model::sketch::geometry::Curve2 {
        mitcad_model::sketch::geometry::Curve2::Line { a, b }
    }

    /// A ring cut open by a web (mitcad#7117): its widest stretch, just under
    /// the inner circle, has its middle 0.013 mm inside that circle, between
    /// its arc and the chord it is sampled as; the ring's point is another.
    #[test]
    fn a_cut_open_rings_point_lies_in_the_ring() {
        let found = regions_of(vec![
            circle_of(25.0),
            circle_of(38.96),
            line_of([-3.5, 20.0], [-3.5, 45.0]),
            line_of([3.5, 20.0], [3.5, 45.0]),
        ]);
        let ring = found
            .iter()
            .position(|r| r.area > 2500.0 && r.holes.is_empty())
            .expect("the ring");
        let p = interior_points(&found)[ring].expect("a point inside");
        let away = p[0].hypot(p[1]);
        assert!(away > 25.0 && away < 38.96, "{p:?}");
    }

    /// A cut's wall point 0.1 mm inside a 237.5 mm circle, half-way along a
    /// chord of its sampled outline, lies beyond the chord but in the disc
    /// (mitcad#7117).
    #[test]
    fn a_point_just_inside_a_wide_arc_lies_in_its_region() {
        let found = regions_of(vec![circle_of(237.5), circle_of(300.0)]);
        assert_eq!(found.len(), 2);
        let disc = found.iter().position(|r| r.holes.is_empty()).unwrap();
        let ring = 1 - disc;
        let a = 2.5_f64.to_radians();
        let at = |r: f64| [r * a.cos(), r * a.sin()];
        assert!(!in_polygon(&found[disc].outline, at(237.4)));
        let loops: Vec<_> = found.iter().map(fine_loops).collect();
        assert!(in_loops(&loops[disc], at(237.4)));
        assert!(!in_loops(&loops[ring], at(237.4)));
        assert!(in_loops(&loops[ring], at(237.6)));
        assert!(!in_loops(&loops[disc], at(237.6)));
        assert!(!in_loops(&loops[ring], at(300.1)));
        // An arc the loop runs through against its own direction.
        let half = regions_of(vec![
            circle_of(200.0),
            circle_of(237.5),
            line_of([-240.0, 0.0], [240.0, 0.0]),
        ]);
        let upper = half
            .iter()
            .find(|r| r.centroid[1] > 100.0)
            .expect("the upper half of the ring");
        let loops = fine_loops(upper);
        let at = |r: f64, degrees: f64| {
            let a = degrees.to_radians();
            [r * a.cos(), r * a.sin()]
        };
        for degrees in [10.0, 47.5, 90.0, 132.5, 170.0] {
            assert!(in_loops(&loops, at(200.1, degrees)), "{degrees}");
            assert!(in_loops(&loops, at(237.4, degrees)), "{degrees}");
            assert!(!in_loops(&loops, at(199.9, degrees)), "{degrees}");
            assert!(!in_loops(&loops, at(237.6, degrees)), "{degrees}");
            assert!(!in_loops(&loops, at(220.0, -degrees)), "{degrees}");
        }
    }

    /// An addition that starts inside earlier material is looked at across
    /// its own reach (mitcad#7117: a rib 95 mm high whose first 14 mm lie in
    /// an earlier web); not where some of it is new near its sketch, nor a
    /// cut, nor one that ends within the depths looked at, nor one of
    /// unknown reach.
    #[test]
    fn an_addition_inside_earlier_material_is_looked_at_across_its_reach() {
        // Two points at one depth: material at the first alone, on the
        // first side.
        let none = [vec![false; 2], vec![false; 2]];
        let web = [vec![true, false], vec![false; 2]];
        let rib = [vec![true, true], vec![false; 2]];
        let depths = beyond_what_was_there(false, Some(95.0), &web, &web).expect("looked at");
        assert!(depths.iter().filter(|&&d| d > 14.0).count() >= 10);
        assert!(depths.iter().all(|&d| d > 0.0 && d < 95.0));
        assert!(beyond_what_was_there(false, Some(95.0), &web, &rib).is_none());
        assert!(beyond_what_was_there(false, Some(95.0), &none, &web).is_none());
        assert!(beyond_what_was_there(true, Some(95.0), &web, &web).is_none());
        assert!(beyond_what_was_there(false, Some(6.0), &web, &web).is_none());
        assert!(beyond_what_was_there(false, None, &web, &web).is_none());
    }

    /// A window's corner beyond a line across it is the cut's where a later
    /// fillet rounded the corner's edge and the cut left no wall along the
    /// line (mitcad#7117).
    #[test]
    fn a_window_s_corner_a_later_fillet_filled() {
        let found = regions_of(vec![
            line_of([0.0, 0.0], [10.0, 0.0]),
            line_of([10.0, 0.0], [10.0, 10.0]),
            line_of([10.0, 10.0], [0.0, 10.0]),
            line_of([0.0, 10.0], [0.0, 0.0]),
            line_of([9.0, 10.0], [10.0, 9.0]),
        ]);
        assert_eq!(found.len(), 2);
        let small = found.iter().position(|r| r.area < 1.0).unwrap();
        let (corner, window) = (&found[small], &found[1 - small]);
        let walls = [[5.0, 0.1], [9.9, 4.5], [4.5, 9.9], [0.1, 5.0]];
        let filled = |rounded: &[[f64; 2]], walls: &[[f64; 2]]| {
            rounded_corner(corner, &[window], rounded, Some(walls))
        };
        assert!(filled(&[[0.0, 0.0], [10.0, 10.0]], &walls));
        // No fillet there, or one where the line meets the window's side.
        assert!(!filled(&[[0.0, 0.0]], &walls));
        assert!(!filled(&[[9.0, 10.0]], &walls));
        // The cut stopped at the line, or its walls are not known.
        let stopped = [walls[0], walls[1], walls[2], walls[3], [9.43, 9.43]];
        assert!(!filled(&[[10.0, 10.0]], &stopped));
        assert!(!filled(&[[10.0, 10.0]], &[]));
        // An addition's, by the rounded edge alone.
        let of_a_boss = |at: [f64; 2]| rounded_corner(corner, &[window], &[at], None);
        assert!(of_a_boss([10.0, 10.0]));
        assert!(!of_a_boss([0.0, 0.0]));
        assert!(!of_a_boss([9.0, 10.0]));
    }

    #[test]
    fn an_addition_leaves_out_loop_regions_empty_on_both_sides() {
        // Regions 0 and 1 are the loop's (a hook and a circle's disc), 2 is
        // outside it; side 0 fills the hook, side 1 nothing.
        let in_loop = |i: usize| i < 2;
        let sides = vec![(1, vec![0]), (0, Vec::new())];
        assert_eq!(
            loop_regions_left_empty(3, &in_loop, |_| true, &sides, true),
            vec![1]
        );
        // Filled on the other side: it stays.
        let both = vec![(1, vec![0]), (1, vec![1])];
        assert!(loop_regions_left_empty(3, &in_loop, |_| true, &both, true).is_empty());
        // Not probed (no point inside found): no evidence, it stays.
        assert!(loop_regions_left_empty(3, &in_loop, |i| i != 1, &sides, true).is_empty());
        // A later item empties material, or the item is a cut: all stay.
        assert!(loop_regions_left_empty(3, &in_loop, |_| true, &sides, false).is_empty());
    }

    /// An edge between faces `a` and `b` of base feature F1 (with its
    /// index) from `p` to `q`.
    fn edge(
        a: u32,
        b: u32,
        index: Option<u32>,
        p: [f64; 3],
        q: [f64; 3],
    ) -> (String, [[f64; 3]; 2]) {
        let mut name = format!("E{{F1:import({a})|F1:import({b})}}");
        if let Some(k) = index {
            name.push_str(&format!("#{k}"));
        }
        (name, [p, q])
    }

    #[test]
    fn edges_joining_the_found_ones_along_their_common_face() {
        // A torus (31) meeting a plane (34) in three pieces, two narrow
        // faces (32, 35) between them, each meeting the torus in one edge
        // from the end of one piece to the start of the next and the plane
        // in two edges away from them.
        let ends = vec![
            edge(31, 34, Some(0), [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            edge(31, 34, Some(1), [2.0, 0.0, 0.0], [3.0, 0.0, 0.0]),
            edge(31, 34, Some(2), [4.0, 0.0, 0.0], [5.0, 0.0, 0.0]),
            edge(31, 32, None, [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]),
            edge(31, 35, None, [3.0, 0.0, 0.0], [4.0, 0.0, 0.0]),
            edge(32, 34, Some(0), [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]),
            edge(32, 34, Some(1), [2.0, 0.0, 0.0], [2.0, 1.0, 0.0]),
            edge(34, 35, Some(0), [3.0, 0.0, 0.0], [3.0, 1.0, 0.0]),
            edge(34, 35, Some(1), [4.0, 0.0, 0.0], [4.0, 1.0, 0.0]),
        ];
        let kept: Vec<String> = ends[..3].iter().map(|(n, _)| n.clone()).collect();
        assert_eq!(
            joining_edges(&kept, &ends, 2, 1e-6),
            vec![ends[3].0.clone(), ends[4].0.clone()]
        );
        // More than the references lost, or none lost: none.
        assert!(joining_edges(&kept, &ends, 1, 1e-6).is_empty());
        assert!(joining_edges(&kept, &ends, 0, 1e-6).is_empty());
        // One edge alone joins nothing.
        assert!(joining_edges(&kept[..1], &ends, 2, 1e-6).is_empty());
        // The face 1 edge from the start of the first piece to the end of
        // the last joins two found edges along the torus too: three, more
        // than lost.
        let mut with_far = ends.clone();
        with_far.push(edge(1, 31, None, [0.0, 0.0, 0.0], [5.0, 0.0, 0.0]));
        assert!(joining_edges(&kept, &with_far, 2, 1e-6).is_empty());
        // Joining edges along both shared faces: which face is not known.
        let mut both = ends[..5].to_vec();
        both.push(edge(34, 40, None, [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]));
        assert!(joining_edges(&kept, &both, 4, 1e-6).is_empty());
    }

    #[test]
    fn region_sets_of_any_size_by_area() {
        // A corpus design's Extrude1: two of five regions make the area
        // the history's new body asks for.
        let areas = [215.189, 123.729, 28.540, 4.811, 4.811];
        let found = area_subsets(&areas, 1016.756 / 3.0, 6);
        assert_eq!(found[0], vec![0, 1]);
        assert!(found.iter().all(|s| {
            let a: f64 = s.iter().map(|&i| areas[i]).sum();
            (a - 338.92).abs() <= 0.05 * 338.92
        }));
        assert!(area_subsets(&areas, 1000.0, 6).is_empty());
        assert!(area_subsets(&[], 10.0, 6).is_empty());
    }

    use mitcad_model::KernelError;

    /// Straight edges along x by name, for [`tangent_chains`]: each name's
    /// start and end.
    struct Lines(Vec<(String, [f64; 3], [f64; 3])>);

    impl Kernel for Lines {
        type Shape = ();
        type Instances = mitcad_model::instances::Here;

        fn extrude(&self, _: &mitcad_model::ExtrudeSpec<'_>) -> Result<(), KernelError> {
            Err(KernelError::Unsupported("extrude"))
        }

        fn solids(&self, _: &()) -> Result<Vec<()>, KernelError> {
            Ok(vec![()])
        }

        fn boolean(
            &self,
            _: mitcad_model::BooleanOp,
            _: &[&()],
            _: &(),
        ) -> Result<mitcad_model::BooleanOutput<()>, KernelError> {
            Err(KernelError::Unsupported("boolean"))
        }

        fn fillet(
            &self,
            _: mitcad_model::FeatureUid,
            _: &(),
            _: &[mitcad_model::FilletSet<'_>],
            _: bool,
        ) -> Result<(), KernelError> {
            Err(KernelError::Unsupported("fillet"))
        }

        fn count_edges(&self, _: &(), _: &mitcad_model::EdgeName) -> usize {
            0
        }

        fn path_point(
            &self,
            _: &(),
            edges: &[mitcad_model::EdgeName],
            at: mitcad_model::datum::PathParameter,
        ) -> Result<mitcad_model::datum::PathPoint, KernelError> {
            let mitcad_model::datum::PathParameter::Fraction(f) = at else {
                return Err(KernelError::Unsupported("paths"));
            };
            let name = edges[0].to_string();
            let (_, a, b) = self
                .0
                .iter()
                .find(|(n, _, _)| *n == name)
                .ok_or(KernelError::Unsupported("paths"))?;
            Ok(mitcad_model::datum::PathPoint {
                point: [
                    a[0] + f * (b[0] - a[0]),
                    a[1] + f * (b[1] - a[1]),
                    a[2] + f * (b[2] - a[2]),
                ],
                tangent: [1.0, 0.0, 0.0],
            })
        }
    }

    /// Edges whose ends lie 1 to 2 µm apart, as an extrusion's end face
    /// gives them where its loop joins the sketch's curves with the edges of
    /// the face it lies on, are one tangent chain (mitcad#1343: a rounding
    /// of 44 edges round a ring was split into 9 features, which no longer
    /// built); edges farther apart than the import's geometric tolerance are
    /// not.
    #[test]
    fn tangent_chains_join_ends_within_the_geometric_tolerance() {
        let name = |k: usize| format!("E{{F1:import({k})|F2:end(r{{c1}})}}");
        let kernel = Lines(vec![
            (name(1), [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            (name(2), [1.0 + 1.7e-6, 0.0, 0.0], [2.0, 0.0, 0.0]),
            (name(3), [2.0 + 0.5e-6, 0.0, 0.0], [3.0, 0.0, 0.0]),
            (name(4), [3.5, 0.0, 0.0], [4.0, 0.0, 0.0]),
        ]);
        let names: Vec<String> = (1..=4).map(name).collect();
        let chains = tangent_chains(&kernel, &(), &names);
        assert_eq!(chains, vec![names[..3].to_vec(), vec![names[3].clone()]]);
        let _tight = refs::GeometricTolerance::set(1e-7);
        assert_eq!(tangent_chains(&kernel, &(), &names).len(), 3);
    }

    /// A fin's top rounded full from both its sides (mitcad#5400): each
    /// side's chain borders the top, the outer end's rounding and the
    /// slope, so the two round a face full and the whole rounding comes
    /// first; chains round two holes in one face share that face only, and
    /// one chain alone rounds nothing full. A name that does not parse
    /// borders no face.
    #[test]
    fn chains_rounding_a_fins_top_from_both_sides_round_it_full() {
        let def = |edges: &[String]| json!({"type": "fillet", "sets": [{"edges": edges}]});
        let top = "F26:side(c16[c15,c17])";
        let end = "F30:fillet(E{F26:side(c16[c15,c17])|F28:side(c17[c13+c14,c16])})";
        let slope = "F28:side(c17[c13+c14,c16])";
        let side = |s: &str| -> Vec<String> {
            [top, end, slope]
                .iter()
                .map(|f| format!("E{{{s}|{f}}}"))
                .collect()
        };
        let near = def(&side("F26:side(c15[c12,c16])"));
        let far = def(&side("F26:side(c17[c16,c12])"));
        assert!(chains_round_a_face_full(&[near.clone(), far.clone()]));
        assert!(chains_round_a_face_full(&[
            def(&["E{F2:end(r{c1})|F3:side(c4)}".to_owned()]),
            near.clone(),
            far
        ]));
        let holes = [
            def(&["E{F2:end(r{c1})|F3:side(c4)}".to_owned()]),
            def(&["E{F2:end(r{c1})|F5:side(c6)}".to_owned()]),
        ];
        assert!(holes.iter().all(|d| {
            d["sets"][0]["edges"][0]
                .as_str()
                .is_some_and(|e| e.parse::<mitcad_model::EdgeName>().is_ok())
        }));
        assert!(!chains_round_a_face_full(&holes));
        assert!(!chains_round_a_face_full(&[near]));
        assert!(!chains_round_a_face_full(&[
            def(&["not an edge".to_owned()]),
            def(&["not an edge".to_owned()])
        ]));
    }

    /// The chains of a rounding built a feature each (mitcad#4450): three
    /// edges between the same two faces, numbered `#0` to `#2` on the body
    /// before the first feature, each a chain of its own. Built `#0` first,
    /// the others would be `#0` and `#1` after it and the last feature's
    /// `#2` would name no edge: they go `#2`, `#1`, `#0`, the un-numbered
    /// chain after them. An order in which no later name shifts stays.
    #[test]
    fn chains_built_one_by_one_round_the_highest_number_first() {
        let wall = |k: u32| format!("E{{F1:import(1)|F2:end(r{{c1}})}}#{k}");
        let other = "E{F1:import(2)|F2:end(r{c1})}".to_owned();
        let chains = vec![
            (vec![wall(0)], 'a'),
            (vec![other.clone()], 'b'),
            (vec![wall(1)], 'c'),
            (vec![wall(2)], 'd'),
        ];
        let order: Vec<char> = against_renumbering(chains)
            .into_iter()
            .map(|(_, c)| c)
            .collect();
        assert_eq!(order, vec!['d', 'c', 'a', 'b']);
        let kept = vec![
            (vec![other], 'b'),
            (vec![wall(2)], 'd'),
            (vec![wall(0)], 'a'),
        ];
        let order: Vec<char> = against_renumbering(kept)
            .into_iter()
            .map(|(_, c)| c)
            .collect();
        assert_eq!(order, vec!['b', 'd', 'a']);
    }

    /// An extent up to a face with an offset (mitcad#3765): the file moves
    /// the face along its outward normal, MitCad along the sweep, so a face
    /// facing back towards the profile takes the offset negated; one
    /// facing on along the sweep, or without a normal, keeps it.
    #[test]
    fn an_offset_up_to_a_face_facing_the_profile_runs_against_the_sweep() {
        let definition = |normal: Option<[f64; 3]>, hint: Option<[f64; 3]>| Definition {
            definition_type: Some("ToEntityExtentDefinition".into()),
            entity: Some(Reference::Face(Box::new(Fingerprint {
                normal_at_point: normal,
                ..Fingerprint::default()
            }))),
            direction_hint: hint,
            ..Definition::default()
        };
        let up = Some([0.0, 0.0, 1.0]);
        let down = Some([0.0, 0.0, -1.0]);
        assert!(offset_against_sweep(&definition(down, up)));
        assert!(offset_against_sweep(&definition(up, down)));
        assert!(!offset_against_sweep(&definition(up, up)));
        // A side face, across the sweep: no side to take.
        assert!(!offset_against_sweep(&definition(
            Some([1.0, 0.0, 0.0]),
            up
        )));
        assert!(!offset_against_sweep(&definition(None, up)));
        assert!(!offset_against_sweep(&definition(down, None)));
        assert_eq!(negated(json!("gap")), json!("-(gap)"));
        assert_eq!(negated(json!(0.02)), json!(-0.02));
    }

    /// An extent up to a body (mitcad#5183): a body wholly apart from the
    /// sketch's plane is reached at its first face whatever the file's
    /// solution byte; one the profile starts on (a seal sketched on a
    /// knob's top, run through the wall under it, mitcad#4068) or across
    /// keeps the decoded far side. The side the body lies on is unchanged.
    #[test]
    fn a_body_apart_from_the_sketch_is_reached_at_its_first_face() {
        let touch = 0.01;
        // A ring sketched 10 mm under a core that reaches 33 mm up.
        assert!(body_apart(10.0, 33.0, touch));
        assert_eq!(body_side(10.0, 33.0, touch), Some(false));
        // The same below the sketch.
        assert!(body_apart(-33.0, -10.0, touch));
        assert_eq!(body_side(-33.0, -10.0, touch), Some(true));
        // Sketched on the body's top face, the body under it.
        assert!(!body_apart(-6.0, 0.0, touch));
        assert_eq!(body_side(-6.0, 0.0, touch), Some(true));
        // Touching within the tolerance is not apart.
        assert!(!body_apart(0.005, 33.0, touch));
        assert!(!body_apart(-33.0, -0.005, touch));
        // A body across the sketch's plane.
        assert!(!body_apart(-3.0, 5.0, touch));
        assert_eq!(body_side(-3.0, 5.0, touch), None);
    }

    #[test]
    fn an_asymmetric_fillet_reads_its_inputs_whatever_its_continuity_flag() {
        // mitcad#3922: a block's top front edge with offsets 3 and 6 mm,
        // the set flagged curvature continuous with weight 1 as the file
        // stores it (its rounding is the conic all the same).
        let parameter = |name: &str, value: f64, unit: &str| json!({"kind": "parameter", "name": name, "value": value, "unit": unit});
        let set = |flipped: Value| {
            json!({"_type": "AsymmetricFilletEdgeSet",
                "continuity": "CurvatureSurfaceContinuityType", "isTangentChain": false,
                "isFlipped": flipped, "tangencyWeight": parameter("d5", 1.0, ""),
                "offsetOne": parameter("d6", 0.3, "mm"), "offsetTwo": parameter("d7", 0.6, "mm"),
                "edges": [{"kind": "edge", "objectType": "BRepEdge", "mid_point": [3.0, 0.0, 2.0],
                    "length": 6.0, "start_point": [0.0, 0.0, 2.0], "end_point": [6.0, 0.0, 2.0],
                    "_f3d": {"object_id": 7, "recipe": "edge",
                             "entities": [[{"tag": "t", "kind": 0, "ops": [3]}]]}}]})
        };
        let detail = |corner: Value, flipped: Value| -> FilletDetail {
            serde_json::from_value(
                json!({"isRollingBallCorner": corner, "edgeSets": [set(flipped)]}),
            )
            .unwrap()
        };
        assert!(read_asymmetric_fillet_inputs(&detail(
            json!(false),
            json!(false)
        )));
        assert!(read_asymmetric_fillet_inputs(&detail(
            json!(true),
            json!(true)
        )));
        // The side flag or the corner flag not decoded: not read.
        assert!(!read_asymmetric_fillet_inputs(&detail(
            json!(false),
            Value::Null
        )));
        assert!(!read_asymmetric_fillet_inputs(&detail(
            Value::Null,
            json!(false)
        )));
        // Nor by the other sizes' rules.
        assert!(!read_constant_fillet_inputs(&detail(
            json!(true),
            json!(false)
        )));
        // An offset without its length unit.
        let mut unitless = detail(json!(false), json!(false));
        if let Some(sets) = unitless.edge_sets.as_mut() {
            sets[0].offset_two = serde_json::from_value(parameter("d7", 0.6, "")).ok();
        }
        assert!(!read_asymmetric_fillet_inputs(&unitless));
    }

    /// The curves that bound regions together (mitcad#3770), on a hinge
    /// slot's sketch: a 7 × 10 mm rectangle (c1–c4) crossed by a smaller
    /// one (c5–c8) that sticks out of it by 0.2 mm on one side, which
    /// splits it into a rim (9.28 mm²) and an inside (60.72 mm²), with a
    /// sliver (1.84 mm²) outside it.
    #[test]
    fn the_curves_around_regions_together_are_those_bounding_them_whole() {
        use mitcad_model::EntityUid;
        use mitcad_model::sketch::geometry::Curve2;
        use mitcad_model::sketch::regions::{RegionCurve, regions};
        let rectangle = |first: u32, a: [f64; 2], b: [f64; 2]| {
            let corners = [[a[0], b[1]], b, [b[0], a[1]], a];
            (0..4).map(move |i| {
                RegionCurve::new(
                    EntityUid(first + i as u32),
                    Curve2::Line {
                        a: corners[i],
                        b: corners[(i + 1) % 4],
                    },
                )
            })
        };
        let curves: Vec<RegionCurve> = rectangle(1, [13.0, 5.0], [20.0, 15.0])
            .chain(rectangle(5, [13.4, 5.4], [20.2, 14.6]))
            .collect();
        let found = regions(&curves);
        assert_eq!(found.len(), 3);
        let key = |area: f64| {
            let r = found
                .iter()
                .find(|r| (r.area - area).abs() < 0.01)
                .unwrap_or_else(|| panic!("no region of {area} mm²"));
            r.profile.key.to_string()
        };
        let (rim, inside, sliver) = (key(9.28), key(60.72), key(1.84));
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // The rim and the inside: the large rectangle, every curve whole.
        assert_eq!(
            boundary_curves(&found, &[rim.clone(), inside.clone()]),
            Some(names(&["c1", "c2", "c3", "c4"]))
        );
        // The inside and the sliver: the small rectangle.
        assert_eq!(
            boundary_curves(&found, &[inside.clone(), sliver.clone()]),
            Some(names(&["c5", "c6", "c7", "c8"]))
        );
        // The inside alone is bounded by parts of curves only.
        assert_eq!(boundary_curves(&found, std::slice::from_ref(&inside)), None);
        assert_eq!(boundary_curves(&found, &[rim, "r{c9}".to_owned()]), None);
        assert_eq!(boundary_curves(&found, &[]), None);

        // The sketch on a face (the reported cube's hinge sketch on a
        // block's face): the slot's top and bottom lines (c1, c3) run on to
        // the face's edge, a circle around the whole slot, and split the
        // face's region in two. Those regions hold the lines' pieces cut at
        // the face's edge, which a profile of curves does not have; the
        // slot's own regions are bounded by the same whole curves.
        use mitcad_model::FeatureUid;
        use mitcad_model::sketch::regions::face_bounded_regions;
        use mitcad_model::topo::{CurveId, EdgeName, FaceName};
        let edge = EdgeName::new(
            FaceName::new(FeatureUid(2), "end", None),
            FaceName::new(FeatureUid(2), "side", None),
        )
        .with_index(0);
        let mut on_face = curves;
        for (uid, a, b) in [
            (1u32, [13.0, 15.0], [25.0, 15.0]),
            (3u32, [25.0, 5.0], [13.0, 5.0]),
        ] {
            on_face[(uid - 1) as usize] = RegionCurve::new(EntityUid(uid), Curve2::Line { a, b });
        }
        on_face.push(RegionCurve::new(
            CurveId::FaceEdge(Box::new(edge.into())),
            Curve2::Circle {
                center: [13.0, 10.0],
                radius: 9.0,
                start: 0.0,
            },
        ));
        let (found, _) = face_bounded_regions(&on_face);
        let top = CurveId::Curve(EntityUid(1));
        assert!(
            found
                .iter()
                .filter(|r| r.profile.face_bounded())
                .flat_map(|r| r.profile.loops.iter().flat_map(|l| &l.segments))
                .any(|s| s.key.curve == top),
            "no face-bounded region holds a piece of the slot's top line"
        );
        let key = |area: f64| {
            let r = found
                .iter()
                .find(|r| !r.profile.face_bounded() && (r.area - area).abs() < 0.01)
                .unwrap_or_else(|| panic!("no region of {area} mm²"));
            r.profile.key.to_string()
        };
        assert_eq!(
            boundary_curves(&found, &[key(9.28), key(60.72)]),
            Some(names(&["c1", "c2", "c3", "c4"]))
        );
    }

    /// mitcad#5500: a 20 × 10 mm rectangle split by two lines 2e-4 mm apart
    /// into two halves and a strip between them. The strip is the sliver of
    /// a set that holds a half (twice its area over its boundary's length,
    /// 2e-4 mm, is below the tolerance of 0.01 mm), not of one that holds
    /// only slivers; a probed set with it comes also without it, its probe
    /// kept.
    #[test]
    fn a_strip_narrower_than_the_tolerance_is_a_sliver_among_wider_regions() {
        use mitcad_model::EntityUid;
        use mitcad_model::sketch::geometry::Curve2;
        use mitcad_model::sketch::regions::{RegionCurve, regions};
        let line = |uid: u32, a: [f64; 2], b: [f64; 2]| {
            RegionCurve::new(EntityUid(uid), Curve2::Line { a, b })
        };
        let curves = vec![
            line(1, [0.0, 0.0], [20.0, 0.0]),
            line(2, [20.0, 0.0], [20.0, 10.0]),
            line(3, [20.0, 10.0], [0.0, 10.0]),
            line(4, [0.0, 10.0], [0.0, 0.0]),
            line(5, [10.0, 0.0], [10.0, 10.0]),
            line(6, [10.0002, 0.0], [10.0002, 10.0]),
        ];
        let found = regions(&curves);
        let region = |from: f64, to: f64| {
            found
                .iter()
                .find(|r| r.area > from && r.area < to)
                .unwrap_or_else(|| panic!("no region of {from} to {to} mm²"))
        };
        let left = region(99.9995, 100.01);
        let right = region(99.99, 99.9995);
        let strip = region(0.0, 0.01);
        let tolerance = 0.01;
        assert_eq!(
            slivers_among(&[left, strip, right], tolerance),
            vec![strip.profile.key.to_string()]
        );
        assert!(slivers_among(&[left, right], tolerance).is_empty());
        assert!(slivers_among(&[strip], tolerance).is_empty());
        // Below a tolerance narrower than the strip, no sliver.
        assert!(slivers_among(&[left, strip, right], 1e-5).is_empty());

        let chosen = [left, strip, right];
        let probed = RegionSet {
            keys: chosen.iter().map(|r| r.profile.key.to_string()).collect(),
            guess: true,
            area: chosen.iter().map(|r| r.area).sum(),
            parts: chosen.iter().map(|r| (r.centroid, r.area)).collect(),
            probe: Some((1.0, 1999.96)),
            slivers: slivers_among(&chosen, tolerance),
            ..RegionSet::default()
        };
        let variants = probed.variants();
        assert_eq!(variants.len(), 2);
        assert_eq!(variants[0].keys.len(), 3);
        assert_eq!(
            variants[1].keys,
            vec![left.profile.key.to_string(), right.profile.key.to_string()]
        );
        assert!((variants[1].area - left.area - right.area).abs() < 1e-9);
        assert_eq!(variants[1].probe, Some((1.0, 1999.96)));
        assert!(variants[1].guess && !variants[1].exact);
    }

    /// A cut whose profile selects a face of 1050.18 mm² besides two
    /// slivers of its sketch takes away 0.775 mm³ over 25 mm (mitcad#5561):
    /// with the face taken into the profile, nothing is left of the change
    /// for the regions; with the face out of the replay's profile, the
    /// regions alone make it. Where the faces leave some of the change, it
    /// stays less the faces, either way.
    #[test]
    fn the_regions_alone_make_a_change_the_faces_left_out_cannot_hold() {
        let close = |a: Option<f64>, b: f64| a.is_some_and(|a| (a - b).abs() < 1e-9);
        assert_eq!(regions_target_area(-0.775, 25.0, 1050.18, false), None);
        assert!(close(
            regions_target_area(-0.775, 25.0, 1050.18, true),
            0.031
        ));
        assert!(close(regions_target_area(-0.775, 25.0, 0.0, false), 0.031));
        // The faces leave some of the change: less the faces.
        assert!(close(regions_target_area(500.0, 10.0, 20.0, true), 30.0));
        assert!(close(regions_target_area(500.0, 10.0, 20.0, false), 30.0));
        // No length swept, no change: none.
        assert_eq!(regions_target_area(500.0, 0.0, 0.0, true), None);
        assert_eq!(regions_target_area(0.0, 10.0, 5.0, true), None);
        assert_eq!(regions_target_area(f64::NAN, 10.0, 0.0, true), None);
    }

    /// mitcad#6282: of a suppressed rounding's two edges, the one the decoder
    /// found ten states before the item is left out; not where two are so,
    /// where it is the only edge, or for an item that is not suppressed.
    #[test]
    fn a_suppressed_dressups_edge_of_an_earlier_state_is_left_out() {
        let edge = |found: &str| Fingerprint {
            mid_point: Some([0.0; 3]),
            f3d: Some(mitcad_dump::FingerprintF3d {
                found: Some(found.to_owned()),
                ..Default::default()
            }),
            ..Fingerprint::default()
        };
        let there = edge("body.smbh before item 142 (suppressed in the file)");
        let earlier = edge("body.smbh 10 states before item 142 (suppressed in the file)");
        let built = edge("body.smbh 10 states before item 142");
        let sets = vec![vec![&there, &earlier]];
        assert!(without_stale_edges(&sets).is_none());
        let (kept, dropped) = without_earlier_edge(&sets).unwrap();
        assert_eq!(dropped, 1);
        assert_eq!(kept, vec![vec![&there]]);
        assert!(without_earlier_edge(&[vec![&there, &earlier, &earlier]]).is_none());
        assert!(without_earlier_edge(&[vec![&earlier]]).is_none());
        assert!(without_earlier_edge(&[vec![&there, &built]]).is_none());
        // An edge no state holds, by its note.
        let unmade = Fingerprint {
            mid_point: None,
            ..edge(mitcad_f3d_design::inputs::NO_STATE_UNMADE_FACE)
        };
        let sets = [vec![&there, &unmade]];
        let (kept, dropped) = without_stale_edges(&sets).unwrap();
        assert_eq!((kept, dropped), (vec![vec![&there]], 1));
    }
}

#[cfg(test)]
mod empty_piece_tests {
    use super::areas_with_empty_pieces;

    /// Area 0 is cut into pieces 1 (filled) and 2 (empty on both sides):
    /// the area goes, its filled piece stays. Without an empty piece, an
    /// unprobed one, a filled one, or where the rule does not apply, none.
    #[test]
    fn an_area_with_an_empty_piece_is_its_filled_pieces() {
        let parent = vec![None, Some(0), Some(0)];
        let sides = vec![(2, vec![0, 1]), (0, vec![0, 1])];
        assert_eq!(
            areas_with_empty_pieces(&[0, 1], &parent, |_| true, &sides, true),
            vec![0]
        );
        let filled = vec![(2, vec![0, 1, 2]), (0, Vec::new())];
        assert!(areas_with_empty_pieces(&[0, 1, 2], &parent, |_| true, &filled, true).is_empty());
        assert!(areas_with_empty_pieces(&[0, 1], &parent, |p| p != 2, &sides, true).is_empty());
        assert!(areas_with_empty_pieces(&[0], &parent, |_| true, &sides, true).is_empty());
        assert!(areas_with_empty_pieces(&[0, 1], &parent, |_| true, &sides, false).is_empty());
    }
}

#[cfg(test)]
mod inside_along_tests {
    use super::*;

    #[test]
    fn depths_along_a_segment_read_its_crossings() {
        // A 100 mm segment from a sketch plane: a plate's material from 0
        // to 10 mm (the plane on its face: entered at the start), a gap,
        // and a second plate from 30 to 40 mm.
        let reach = 100.0;
        let crossings = [(0.0, true), (0.1, false), (0.3, true), (0.4, false)];
        let inside = |depth: f64| inside_on_line(&crossings, reach, depth);
        assert_eq!(inside(0.5), Some(true));
        assert_eq!(inside(7.0), Some(true));
        assert_eq!(inside(15.0), Some(false));
        assert_eq!(inside(35.0), Some(true));
        assert_eq!(inside(45.0), Some(false));
        // On a face (a pocket's floor at a sampled depth), or nearly: for
        // the classifier.
        assert_eq!(inside(10.0), None);
        assert_eq!(inside(30.0005), None);
        // No crossings: outside.
        assert_eq!(inside_on_line(&[], reach, 3.0), Some(false));
        // Crossings that do not take turns (one missed), do not end leaving
        // the material or do not start entering it (the line starts outside
        // the body): for the classifier at every depth.
        let missed = [(0.0, true), (0.3, true), (0.4, false)];
        assert_eq!(inside_on_line(&missed, reach, 35.0), None);
        let open = [(0.0, true), (0.1, false), (0.3, true)];
        assert_eq!(inside_on_line(&open, reach, 5.0), None);
        let late = [(0.1, false), (0.3, true), (0.4, false)];
        assert_eq!(inside_on_line(&late, reach, 35.0), None);
    }

    #[test]
    fn a_cut_clearly_takes_material_where_much_of_its_tool_is_in_it() {
        // A 100 mm2 region cut 10 mm deep into bodies of a million mm3
        // (mitcad#4970).
        let volume = 1.0e6;
        // Half its points in the material: about 500 of its 1000 mm3.
        assert!(takes_material(&[(100.0, 40, 20)], 10.0, volume));
        // A few points (beside the walls of a pocket the cut made already).
        assert!(!takes_material(&[(100.0, 40, 3)], 10.0, volume));
        // A tenth of the tool: within what the sampling can stray.
        assert!(!takes_material(&[(100.0, 40, 4)], 10.0, volume));
        // Half the tool, but far less than changes the bodies' measures.
        assert!(!takes_material(&[(100.0, 40, 20)], 10.0, 1.0e10));
        // A region without points counts for nothing.
        assert!(takes_material(
            &[(100.0, 40, 20), (5000.0, 0, 0)],
            10.0,
            volume
        ));
        assert!(!takes_material(&[], 10.0, volume));
    }

    #[test]
    fn one_line_through_each_sample_tells_both_sides() {
        use mitcad_model::testing::{MockKernel, MockShape};
        // A 10 mm cube; a sample on its top face and one beside it, as a
        // sketch on the face has them (mitcad#4970).
        let kernel = MockKernel::default();
        kernel.box_faces.set(true);
        let shape = MockShape::imported("a", 6);
        let starts = [[5.0, 5.0, 10.0], [20.0, 5.0, 10.0]];
        let depths = [0.5, 3.0, 12.0];
        let [along, against] =
            inside_both_ways(&kernel, &shape, &starts, [0.0, 0.0, 1.0], &depths).unwrap();
        // Above the face: no material at any depth.
        assert_eq!(along, vec![false; 6]);
        // Below it: the cube's material down to its bottom 10 mm under the
        // face, none beside it (depth by depth: 0.5, 3 and 12 mm).
        assert_eq!(against, vec![true, false, true, false, false, false]);
    }

    /// mitcad#5975: a rectangle cut into wide regions by three strips
    /// (mitcad#5944 has two), the area of the narrowest set to a speck's
    /// (3e-9 mm², a triangle beside a half ring in the report #1997
    /// design), below a square of the tolerance (1e-4 mm²).
    /// The speck takes no part in the choice: the area the change asks for
    /// still keeps the strip it holds, and never the speck, whichever way
    /// the target holds it. With the speck counted, half its area was the
    /// most a choice could be off, and none was kept.
    #[test]
    fn a_speck_among_the_slivers_leaves_the_choice_to_the_others() {
        use mitcad_model::EntityUid;
        use mitcad_model::sketch::geometry::Curve2;
        use mitcad_model::sketch::regions::{RegionCurve, regions};
        let line = |uid: u32, a: [f64; 2], b: [f64; 2]| {
            RegionCurve::new(EntityUid(uid), Curve2::Line { a, b })
        };
        let curves = vec![
            line(1, [0.0, 0.0], [20.0, 0.0]),
            line(2, [20.0, 0.0], [20.0, 10.0]),
            line(3, [20.0, 10.0], [0.0, 10.0]),
            line(4, [0.0, 10.0], [0.0, 0.0]),
            line(5, [10.0, 0.0], [10.0, 10.0]),
            line(6, [10.0004, 0.0], [10.0004, 10.0]),
            line(7, [15.0, 0.0], [15.0, 10.0]),
            line(8, [15.0002, 0.0], [15.0002, 10.0]),
            line(9, [5.0, 0.0], [5.0, 10.0]),
            line(10, [5.0001, 0.0], [5.0001, 10.0]),
        ];
        let found = regions(&curves);
        let region = |from: f64, to: f64| {
            found
                .iter()
                .find(|r| r.area > from && r.area < to)
                .unwrap_or_else(|| panic!("no region of {from} to {to} mm²"))
        };
        let wide_strip = region(0.003, 0.005);
        let narrow_strip = region(0.0015, 0.003);
        let mut speck = region(0.0005, 0.0015).clone();
        speck.area = 3e-9;
        let wide_regions: Vec<&Region> = found.iter().filter(|r| r.area > 1.0).collect();
        assert_eq!(wide_regions.len(), 4);
        let mut chosen: Vec<&Region> = wide_regions.clone();
        chosen.extend([wide_strip, narrow_strip, &speck]);
        let slivers = slivers_among(&chosen, 0.01);
        assert_eq!(slivers.len(), 3);
        let wide: f64 = wide_regions.iter().map(|r| r.area).sum();
        let key = |r: &Region| r.profile.key.to_string();
        for target in [
            wide + narrow_strip.area,
            wide + narrow_strip.area + speck.area,
        ] {
            assert_eq!(
                slivers_by_area(&chosen, &slivers, Some(target), 0.01),
                Some(vec![key(narrow_strip)])
            );
        }
        // A target that holds every sliver that counts, or none: no choice.
        let both = wide + wide_strip.area + narrow_strip.area;
        assert_eq!(slivers_by_area(&chosen, &slivers, Some(both), 0.01), None);
        assert_eq!(slivers_by_area(&chosen, &slivers, Some(wide), 0.01), None);
        // A set of the wide regions, the narrow strip and no speck comes
        // between the one with all three slivers and the one with none.
        let probed = RegionSet {
            keys: chosen.iter().map(|r| key(r)).collect(),
            guess: true,
            area: chosen.iter().map(|r| r.area).sum(),
            parts: chosen.iter().map(|r| (r.centroid, r.area)).collect(),
            probe: Some((1.0, 1999.0)),
            slivers: slivers.clone(),
            ..RegionSet::default()
        };
        let kept = slivers_by_area(&chosen, &slivers, Some(wide + narrow_strip.area), 0.01);
        let variants = probed.variants_keeping(kept.as_deref());
        assert_eq!(variants.len(), 3);
        assert_eq!(variants[0].keys.len(), 7);
        assert_eq!(variants[1].keys.len(), 5);
        assert!(variants[1].keys.contains(&key(narrow_strip)));
        assert!(!variants[1].keys.contains(&key(&speck)));
        assert_eq!(variants[2].keys.len(), 4);
    }
}

#[cfg(test)]
mod short_probe_5975_tests {
    use super::*;

    fn set(keys: &[&str], area: f64, probed: bool) -> RegionSet {
        RegionSet {
            keys: keys.iter().map(|k| k.to_string()).collect(),
            guess: true,
            area,
            probe: probed.then_some((-1.0, -0.775)),
            ..RegionSet::default()
        }
    }

    fn keys(sets: &[RegionSet]) -> Vec<Vec<String>> {
        sets.iter().map(|s| s.keys.clone()).collect()
    }

    /// mitcad#5975: a cut whose change asks for 0.031 mm² of its sketch's
    /// regions (a half ring of 0.0282, a strip of 0.0027 and a triangle of
    /// 3.4e-9 mm², all narrower than the tolerance). The probe finds the
    /// triangle alone; the sets of the change's area that hold it come
    /// before it, the one that does not hold it after. A probed set of the
    /// change's area, one with a wide region, or one with no area set
    /// holding it keeps its place; so does every set without a target.
    #[test]
    fn a_probed_set_of_slivers_short_of_the_change_comes_after_its_area_sets() {
        let narrow: std::collections::HashSet<String> = ["ring", "strip", "triangle", "wedge"]
            .iter()
            .map(|k| k.to_string())
            .collect();
        let target = 0.031;
        let sets = vec![
            set(&["triangle"], 3.4e-9, true),
            set(&["ring", "strip"], 0.0309, false),
            set(&["ring", "strip", "triangle"], 0.0309, false),
            set(&["ring", "wedge"], 0.0317, false),
        ];
        let ordered = area_sets_before_short_probes(sets.clone(), target, &narrow);
        assert_eq!(
            keys(&ordered),
            vec![
                vec!["ring", "strip", "triangle"],
                vec!["triangle"],
                vec!["ring", "strip"],
                vec!["ring", "wedge"],
            ]
        );
        // What the probe found goes to the set that holds it (mitcad#6087).
        assert_eq!(ordered[0].probe, Some((-1.0, -0.775)));
        assert!(ordered[1..].iter().all(|s| s.probe.is_none()));

        // No target, or one the probed set makes: as they were.
        assert_eq!(
            keys(&area_sets_before_short_probes(
                sets.clone(),
                f64::NAN,
                &narrow
            )),
            keys(&sets)
        );
        assert_eq!(
            keys(&area_sets_before_short_probes(
                sets.clone(),
                3.4e-9,
                &narrow
            )),
            keys(&sets)
        );
        // A wide region among the probed ones: the probe saw it.
        let mut wide = sets.clone();
        wide[0] = set(&["triangle", "block"], 3.4e-9, true);
        wide[2] = set(&["block", "ring", "strip", "triangle"], 0.0309, false);
        assert_eq!(
            keys(&area_sets_before_short_probes(
                wide.clone(),
                target,
                &narrow
            )),
            keys(&wide)
        );
        // No set of the change's area holds the probed regions.
        let apart = vec![
            set(&["strip", "wedge"], 0.0062, true),
            set(&["ring", "strip"], 0.0309, false),
        ];
        assert_eq!(
            keys(&area_sets_before_short_probes(
                apart.clone(),
                target,
                &narrow
            )),
            keys(&apart)
        );
        assert_eq!(
            area_sets_before_short_probes(apart, target, &narrow)[0].probe,
            Some((-1.0, -0.775))
        );
    }
}

#[cfg(test)]
mod across_a_wall_tests {
    use super::{Shape, across_a_wall};

    /// Two 10 mm squares side by side, the right one with a hole a third
    /// region fills: across the wall between the squares from either side
    /// lies the other, across the hole's edge what fills it; away from
    /// every wall nothing.
    #[test]
    fn the_region_across_the_nearest_wall() {
        let square = |x: f64, y: f64, w: f64| vec![[x, y], [x + w, y], [x + w, y + w], [x, y + w]];
        let outlines = [
            square(0.0, 0.0, 10.0),
            square(10.0, 0.0, 10.0),
            square(14.0, 4.0, 2.0),
        ];
        let holes = [Vec::new(), vec![square(14.0, 4.0, 2.0)], Vec::new()];
        let shapes: Vec<Shape> = outlines
            .iter()
            .zip(&holes)
            .map(|(o, h)| (&o[..], &h[..]))
            .collect();
        assert_eq!(across_a_wall(&shapes, [9.9, 5.0]), [1]);
        assert_eq!(across_a_wall(&shapes, [10.1, 5.0]), [0]);
        assert_eq!(across_a_wall(&shapes, [13.9, 5.0]), [2]);
        assert_eq!(across_a_wall(&shapes, [15.9, 5.0]), [1]);
        assert!(across_a_wall(&shapes, [5.0, 5.0]).is_empty());
        // The outer wall has nothing beyond it.
        assert!(across_a_wall(&shapes, [0.1, 5.0]).is_empty());
        assert!(across_a_wall(&shapes, [-0.1, 5.0]).is_empty());
    }
}

#[cfg(test)]
mod whole_scale_6547_tests {
    use super::*;

    fn item(object_type: &str, detail: Value) -> TimelineItem {
        let item = json!({"index": 0, "objectType": object_type, "detail": detail});
        serde_json::from_value(item).expect("an item")
    }

    /// Moves and scales of a part's one body, one after another, are taken
    /// back as one.
    #[test]
    fn moves_and_scales_of_the_whole_body_are_taken_back() {
        let scaled = |detail: Value| whole_move(&item("ScaleFeature", detail));
        let scale = scaled(json!({"_whole_centre": [10.0, 20.0, 5.0],
            "scaleFactor": {"value": 2.0}}))
        .expect("a scale");
        // Its centre stays where it is.
        for (a, b) in scale
            .apply_point([10.0, 20.0, 5.0])
            .iter()
            .zip([10.0, 20.0, 5.0])
        {
            assert!((a - b).abs() < 1e-12);
        }
        // Its centre not known, and a factor that is none.
        assert!(scaled(json!({"scaleFactor": {"value": 2.0}})).is_none());
        assert!(
            scaled(json!({"_whole_centre": [0.0, 0.0, 0.0], "scaleFactor": {"value": 0.0}}))
                .is_none()
        );
        let turned = Transform::rotation([1.0, 2.0, 3.0], [0.0, 0.6, 0.8], 0.7).expect("a turn");
        let point = [3.0, -7.0, 11.0];
        for moved in [scale, turned, turned.after(&scale), scale.after(&turned)] {
            let back = taken_back(&moved).apply_point(moved.apply_point(point));
            for (a, b) in back.iter().zip(point) {
                assert!((a - b).abs() < 1e-9, "{back:?}");
            }
        }
    }
}
