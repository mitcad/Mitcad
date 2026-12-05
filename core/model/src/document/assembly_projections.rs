// SPDX-License-Identifier: MIT
//! Assembly projections (mitcad#3496): projections of the assembly around
//! a design edited in place that stay linked to the assembly's file
//! (`mitcad_sketch::assembly_projection`).
//!
//! While the design is edited in place, a projection of the assembly's
//! geometry made with Link to Assembly is kept as such a record instead of
//! being frozen ([`Document::link_in_place_projections`]): the holder's
//! side of the mode ([`super::edit_in_place::InPlaceLinks`]) says where the
//! picked body is in the holder, and the face or edge is named as the
//! holder names it (the body shown around the design is a moved copy of
//! the holder's, its faces and edges in the same order).
//!
//! The design opens on its own: the entities keep their last geometry. An
//! update is explicit and takes two documents, as Update Link reads a file:
//! the design lists what each projection needs from which assembly
//! ([`Document::assembly_projections`]), the assembly's document gives the
//! source curves in the design's coordinates, or why it cannot
//! ([`Document::assembly_projection_sources`]), and the design moves the
//! entities to them in one undo step
//! ([`Document::update_assembly_projections`]). A repair does the same
//! with another file in the place of a moved or missing assembly, refused
//! as a whole unless that file has every source where the projections were
//! made, with the same names. A source that is gone, a placement taken
//! away, a design no longer linked there, a reference that would be
//! circular: the projection keeps its last geometry, and the line says why.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::components::{followed_link, normalized, recorded_link_path};
use super::{Document, ModelError, invalid};
use crate::assembly::inverse;
use crate::features::{FeatureDef, FeatureEntry, OccurrencePath};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::{Curve3, Kernel};
use crate::links::OccurrenceLink;
use crate::sketch::assembly_projection::{AssemblyNames, AssemblyProjection};
use crate::sketch::project;
use crate::topo::TopoName;
use crate::transform::Transform;

/// What one assembly projection needs from its assembly: the design's
/// `assembly_projections` query lists them, the assembly's
/// `assembly_projection_sources` query answers them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssemblyProjectionRequest {
    /// The sketch and the projection's place in its `assembly_projections`.
    pub sketch: FeatureUid,
    pub index: usize,
    pub component: ComponentUid,
    pub edited: OccurrencePath,
    #[serde(default)]
    pub occurrence: OccurrencePath,
    pub body: BodyUid,
    pub source: TopoName,
    #[serde(default)]
    pub outline: bool,
    /// The sketch's normal in the design's coordinates: a face's outline
    /// is seen along it.
    pub direction: [f64; 3],
    /// The design's file: the assembly must link it at `component`.
    #[serde(default)]
    pub design: Option<PathBuf>,
    #[serde(default)]
    pub names: AssemblyNames,
    /// A repair: the placements must have the names they had.
    #[serde(default)]
    pub check_names: bool,
}

/// The source of one assembly projection as its assembly gives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssemblyProjectionSource {
    pub sketch: FeatureUid,
    pub index: usize,
    /// Its curves in the design's coordinates; none with a problem.
    #[serde(default)]
    pub curves: Vec<Curve3>,
    /// From the source body's coordinates into the design's.
    #[serde(default)]
    pub transform: Option<Transform>,
    /// Why it cannot be given, in words.
    #[serde(default)]
    pub problem: Option<String>,
}

/// The assembly projections of a design linked to one assembly file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblyProjectionList {
    /// The path the projections record.
    pub assembly: String,
    /// The file it is followed to, when it is there.
    pub file: Option<PathBuf>,
    /// Why it is not followed, in words.
    pub problem: Option<String>,
    /// The sketches with projections of it.
    pub sketches: Vec<FeatureUid>,
    pub requests: Vec<AssemblyProjectionRequest>,
}

/// What [`Document::update_assembly_projections`] did.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AssemblyProjectionsUpdated {
    /// The sketches that changed.
    pub updated: Vec<FeatureUid>,
    /// A line in words for what kept its last geometry, or that all is up
    /// to date.
    pub messages: Vec<String>,
    /// The undo step, when there is one.
    pub label: Option<String>,
    /// How many lines say that a projection (or some of its curves) kept
    /// its last geometry.
    pub kept: usize,
}

/// The line of a projection that cannot link to the assembly because it
/// would refer to the design itself.
const CIRCULAR: &str = "linking this geometry would make a circular reference: it belongs to \
                        this design itself, placed again in the assembly; project it with Link \
                        to Assembly off";

impl<K: Kernel> Document<K> {
    /// Keeps the projections of `sketch` of the assembly around the design
    /// edited in place as assembly projections linked to the assembly's
    /// file (mitcad#3496: `sketch.project` with `assembly_link`), instead
    /// of the freezing that follows the command: in the command's undo
    /// step. Returns how many; none outside the mode. Refused, with the
    /// reason in words, for geometry that cannot be linked: a vertex, a
    /// section, another placement of the design itself, an assembly not
    /// saved or outside the design's project.
    pub fn link_in_place_projections(&mut self, sketch: FeatureUid) -> Result<usize, ModelError> {
        let (Some(mode), Some(links)) = (self.in_place.clone(), self.in_place_links.clone()) else {
            return Err(invalid(
                "Link to Assembly works while the design is edited in place in an assembly",
            ));
        };
        let Some(entry) = self.state.entry(sketch).cloned() else {
            return Err(invalid(format!("{sketch} does not exist")));
        };
        let FeatureDef::Sketch(def) = &entry.def else {
            return Err(invalid(format!("{} is not a sketch", entry.name)));
        };
        let around = |l: &OccurrenceLink| l.source.0.first() == Some(&mode.occurrence);
        if !def
            .projections
            .iter()
            .any(|p| p.link.as_ref().is_some_and(around))
        {
            return Ok(0);
        }
        let Some(file) = links.file.as_deref() else {
            return Err(invalid(
                "the assembly is not saved yet, so a projection cannot link to it: save the \
                 assembly, or project with Link to Assembly off",
            ));
        };
        let Some(base) = self.source_directory() else {
            return Err(invalid(
                "the design is not saved yet, so a projection cannot link to its assembly",
            ));
        };
        let file = normalized(&std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf()));
        let recorded = recorded_link_path(&file.to_string_lossy(), &file, Some(&base));
        if followed_link(&recorded, Some(&base)).is_err() {
            return Err(invalid(
                "the assembly's file is outside this design's project, so a projection cannot \
                 link to it: keep both in one project, or project with Link to Assembly off",
            ));
        }
        // The design holding the assembly would hold itself.
        let holds_assembly = self.state.assembly.components.iter().any(|c| {
            c.link
                .as_ref()
                .and_then(|l| followed_link(&l.path, Some(&base)).ok())
                .is_some_and(|p| p == file)
        });
        if holds_assembly {
            return Err(invalid(CIRCULAR));
        }
        // Where the sources are now, as an edit starts.
        let mut def = self
            .sketch_output(sketch)
            .and_then(|o| project::with_moved(def, &o.moved))
            .unwrap_or_else(|| def.clone());
        let mut made = Vec::new();
        let mut kept = Vec::new();
        for projection in std::mem::take(&mut def.projections) {
            let Some(link) = projection.link.clone().filter(around) else {
                kept.push(projection);
                continue;
            };
            let refused = || {
                invalid(
                    "only edges and faces of the assembly's bodies can be linked to the \
                     assembly; project this geometry with Link to Assembly off",
                )
            };
            let crate::sketch::ProjectionSource::Topo(name) = &projection.source else {
                return Err(refused());
            };
            let plain = !projection.section
                && projection.chain.is_empty()
                && projection.part.is_none()
                && projection.after.is_none()
                && !matches!(name, TopoName::Vertex(_));
            let Some(body) = projection
                .body
                .filter(|b| plain && Some(b.feature) == mode.feature)
            else {
                return Err(refused());
            };
            let Some(source) = links.sources.get(body.index as usize) else {
                return Err(refused());
            };
            if source.circular {
                return Err(invalid(CIRCULAR));
            }
            let named = self
                .body_shape(body)
                .and_then(|shown| holder_name(self.kernel(), shown, &source.shape, name));
            let Some(named) = named else {
                return Err(invalid(
                    "the picked geometry has no lasting name in the assembly, so it cannot be \
                     linked; project it with Link to Assembly off",
                ));
            };
            made.push(AssemblyProjection {
                assembly: recorded.clone(),
                component: links.component,
                edited: OccurrencePath(links.edited.clone()),
                occurrence: OccurrencePath(source.path.clone()),
                body: source.body,
                source: named,
                outline: projection.outline,
                target: link.target.clone(),
                transform: source.transform,
                names: AssemblyNames {
                    edited: links.edited_name.clone(),
                    occurrence: source.path_name.clone(),
                },
                entities: projection.entities.clone(),
            });
        }
        def.projections = kept;
        let count = made.len();
        def.assembly_projections.extend(made);
        let mut next = self.state.clone();
        let position = next.require(sketch)?;
        next.features[position] = Arc::new(FeatureEntry {
            def: FeatureDef::Sketch(def),
            ..entry
        });
        let depth = self.undo_depth();
        let label = self.undo_label().unwrap_or("Project").to_owned();
        let named = label.clone();
        self.apply(move |state| {
            *state = next;
            Ok((named, ()))
        })?;
        if depth > 0 {
            self.merge_undo(depth - 1, &label);
        }
        Ok(count)
    }

    /// The design's assembly projections by the assembly file they are
    /// linked to (mitcad#3496), with what each needs from it: the
    /// `assembly_projections` query. `base` is the design's folder (the
    /// one it was read from when left out), `design` its file, which the
    /// assembly must link.
    pub fn assembly_projections(
        &self,
        base: Option<&Path>,
        design: Option<&Path>,
    ) -> Vec<AssemblyProjectionList> {
        let base = base
            .map(Path::to_path_buf)
            .or_else(|| self.source_directory());
        let mut lists: Vec<AssemblyProjectionList> = Vec::new();
        for entry in &self.state.features {
            let FeatureDef::Sketch(def) = &entry.def else {
                continue;
            };
            if def.assembly_projections.is_empty() {
                continue;
            }
            let normal = self.sketch_output(entry.uid).map(|o| o.frame.normal());
            for (index, p) in def.assembly_projections.iter().enumerate() {
                let direction = normal.map_or([0.0, 0.0, 1.0], |n| {
                    self.path_transform(&p.target.0).apply_vector(n)
                });
                let request = AssemblyProjectionRequest {
                    sketch: entry.uid,
                    index,
                    component: p.component,
                    edited: p.edited.clone(),
                    occurrence: p.occurrence.clone(),
                    body: p.body,
                    source: p.source.clone(),
                    outline: p.outline,
                    direction,
                    design: design.map(Path::to_path_buf),
                    names: p.names.clone(),
                    check_names: false,
                };
                let at = match lists.iter().position(|l| l.assembly == p.assembly) {
                    Some(at) => at,
                    None => {
                        let (file, problem) = match followed_link(&p.assembly, base.as_deref()) {
                            Ok(file) if file.is_file() => (Some(file), None),
                            Ok(_) => (
                                None,
                                Some(
                                    "the assembly's file is not there: it was moved, renamed or \
                                     deleted; choose its file to repair the projections"
                                        .to_owned(),
                                ),
                            ),
                            Err(why) => (None, Some(why.problem())),
                        };
                        lists.push(AssemblyProjectionList {
                            assembly: p.assembly.clone(),
                            file,
                            problem,
                            sketches: Vec::new(),
                            requests: Vec::new(),
                        });
                        lists.len() - 1
                    }
                };
                let list = &mut lists[at];
                if !list.sketches.contains(&entry.uid) {
                    list.sketches.push(entry.uid);
                }
                list.requests.push(request);
            }
        }
        lists
    }

    /// The sources of assembly projections in this document, the
    /// assembly (mitcad#3496): for each request its curves in the design's
    /// coordinates, or why they cannot be given (the `assembly_projection_
    /// sources` query).
    pub fn assembly_projection_sources(
        &self,
        requests: &[AssemblyProjectionRequest],
    ) -> Vec<AssemblyProjectionSource> {
        let instances = self.instances();
        requests
            .iter()
            .map(|request| {
                let found = self.assembly_projection_source(request, &instances);
                let (curves, transform, problem) = match found {
                    Ok((curves, transform)) => (curves, Some(transform), None),
                    Err(problem) => (Vec::new(), None, Some(problem)),
                };
                AssemblyProjectionSource {
                    sketch: request.sketch,
                    index: request.index,
                    curves,
                    transform,
                    problem,
                }
            })
            .collect()
    }

    /// One source of [`Document::assembly_projection_sources`].
    fn assembly_projection_source(
        &self,
        request: &AssemblyProjectionRequest,
        instances: &[super::components::InstanceView],
    ) -> Result<(Vec<Curve3>, Transform), String> {
        let a = &self.state.assembly;
        let base = self.source_directory();
        let linked_file = |c: ComponentUid| {
            a.component(c)
                .and_then(|d| d.link.as_ref())
                .and_then(|l| followed_link(&l.path, base.as_deref()).ok())
        };
        let design = request.design.as_deref().map(normalized);
        let link = a
            .component(request.component)
            .and_then(|c| c.link.as_ref())
            .ok_or_else(|| {
                "the assembly no longer has the linked component that stands for this design"
                    .to_owned()
            })?;
        if let Some(design) = &design
            && linked_file(request.component).as_ref() != Some(design)
        {
            return Err(
                "the assembly no longer links this design where the projection was made".to_owned(),
            );
        }
        let edited = &request.edited.0;
        let placed = !edited.is_empty()
            && crate::joints::path_component(a, ComponentUid::ROOT, edited)
                == Ok(request.component);
        if !placed {
            return Err(
                "the placement of this design the projection was made in is no longer in the \
                 assembly"
                    .to_owned(),
            );
        }
        let path = &request.occurrence.0;
        let Ok(holder) = crate::joints::path_component(a, ComponentUid::ROOT, path) else {
            return Err(
                "the placement the projected geometry was in is no longer in the assembly"
                    .to_owned(),
            );
        };
        // Geometry of the design itself, in another placement of it.
        let circular = std::iter::once(holder)
            .chain(
                path.iter()
                    .filter_map(|o| a.occurrence(*o).map(|o| o.component)),
            )
            .any(|c| {
                c == request.component
                    || design
                        .as_ref()
                        .is_some_and(|d| linked_file(c).as_ref() == Some(d))
            });
        if circular {
            return Err(
                "the projected geometry belongs to this design itself, placed again in the \
                 assembly: a circular reference cannot be updated"
                    .to_owned(),
            );
        }
        if request.check_names
            && (a.path_name(edited) != request.names.edited
                || a.path_name(path) != request.names.occurrence)
        {
            return Err(
                "the assembly has other components where the projected geometry was, so it may \
                 be another assembly's geometry"
                    .to_owned(),
            );
        }
        let gone = || "the body the geometry was projected from is no longer in the assembly";
        let instance = instances
            .iter()
            .find(|i| i.path == *path && i.body == request.body)
            .ok_or_else(|| gone().to_owned())?;
        let shape = self
            .body_shape(request.body)
            .ok_or_else(|| gone().to_owned())?;
        // As the assembly shows the design edited in place around it.
        let top = link
            .tree
            .as_ref()
            .and_then(|t| t.top)
            .map_or(Transform::IDENTITY, |t| t.placement);
        let into = top.after(&inverse(&self.path_transform(edited)));
        let transform = into.after(&instance.transform);
        let direction = inverse(&transform).apply_vector(request.direction);
        let kernel = self.kernel();
        let curves = match (&request.source, request.outline) {
            (TopoName::Face(_), true) => {
                crate::features::sketch::projected_curves(kernel, shape, &request.source, direction)
                    .map(|(curves, _)| curves)
            }
            _ => kernel.curves_of(shape, &request.source),
        }
        .map_err(|e| format!("the projected geometry could not be read: {e}"))?;
        if curves.is_empty() {
            return Err(
                "the edge or face the geometry was projected from is no longer in the assembly"
                    .to_owned(),
            );
        }
        let curves = curves
            .iter()
            .map(|c| project::transform_curve(&transform, c))
            .collect();
        Ok((curves, transform))
    }

    /// Moves the entities of the assembly projections linked to `assembly`
    /// (the path they record) to the curves `sources` give, read from the
    /// assembly's document of `file` (mitcad#3496: Update Assembly
    /// Projections), in one undo step; each entity the fresh curve of its
    /// kind most like it, one that finds none keeping its last geometry. A
    /// source with a problem keeps its projection as it is, with a line.
    /// With `repair`, `file` takes the place of a moved or missing
    /// assembly: the projections record it from then on, and the repair is
    /// refused unless every source is there. `base`: the design's folder.
    pub fn update_assembly_projections(
        &mut self,
        assembly: &str,
        file: &Path,
        repair: bool,
        sources: &[AssemblyProjectionSource],
        base: Option<&Path>,
    ) -> Result<AssemblyProjectionsUpdated, ModelError> {
        let Some(base) = base
            .map(Path::to_path_buf)
            .or_else(|| self.source_directory())
        else {
            return Err(invalid(
                "save the design first: the assembly's file is found from its folder",
            ));
        };
        let file = normalized(&std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf()));
        let recorded = if repair {
            let recorded = recorded_link_path(&file.to_string_lossy(), &file, Some(&base));
            followed_link(&recorded, Some(&base)).map_err(|why| {
                invalid(format!(
                    "the chosen assembly cannot be linked: {}",
                    why.problem()
                ))
            })?;
            recorded
        } else {
            match followed_link(assembly, Some(&base)) {
                Ok(followed) if followed == file => assembly.to_owned(),
                _ => {
                    return Err(invalid(
                        "the file read is not the assembly these projections are linked to",
                    ));
                }
            }
        };
        let sketches: Vec<FeatureEntry> = self
            .state
            .features
            .iter()
            .filter(|e| match &e.def {
                FeatureDef::Sketch(def) => def
                    .assembly_projections
                    .iter()
                    .any(|p| p.assembly == assembly),
                _ => false,
            })
            .map(|e| (**e).clone())
            .collect();
        if sketches.is_empty() {
            return Err(invalid(
                "no projection of this design is linked to that assembly",
            ));
        }
        let by_place: BTreeMap<(FeatureUid, usize), &AssemblyProjectionSource> =
            sources.iter().map(|s| ((s.sketch, s.index), s)).collect();
        if repair {
            for entry in &sketches {
                let FeatureDef::Sketch(def) = &entry.def else {
                    continue;
                };
                for (index, p) in def.assembly_projections.iter().enumerate() {
                    if p.assembly != assembly {
                        continue;
                    }
                    let problem = match by_place.get(&(entry.uid, index)) {
                        Some(source) => source.problem.clone(),
                        None => Some("the chosen file gave nothing for it".to_owned()),
                    };
                    if let Some(problem) = problem {
                        return Err(invalid(format!(
                            "the chosen file cannot take the place of the assembly: {problem}"
                        )));
                    }
                }
            }
        }
        let mut out = AssemblyProjectionsUpdated::default();
        let mut next = self.state.clone();
        for entry in sketches {
            let FeatureDef::Sketch(def) = &entry.def else {
                continue;
            };
            self.state.editable(entry.component)?;
            let name = entry.name.clone();
            let Some(output) = self.sketch_output(entry.uid) else {
                out.kept += 1;
                out.messages.push(format!(
                    "{name}: the sketch does not evaluate, so its projections of the assembly \
                     keep their last geometry"
                ));
                continue;
            };
            let frame = output.frame;
            let start = project::with_moved(def, &output.moved).unwrap_or_else(|| def.clone());
            let mut temp = start.clone();
            let mut found: Vec<Vec<Curve3>> = Vec::new();
            let mut records = start.assembly_projections.clone();
            let mut places = Vec::new();
            for (index, record) in records.iter_mut().enumerate() {
                if record.assembly != assembly {
                    continue;
                }
                record.assembly = recorded.clone();
                let source = by_place.get(&(entry.uid, index));
                let curves = match source {
                    Some(source) if source.problem.is_none() => {
                        if let Some(transform) = source.transform {
                            record.transform = transform;
                        }
                        // Into the sketch's component's coordinates.
                        let into = inverse(&self.path_transform(&record.target.0));
                        source
                            .curves
                            .iter()
                            .map(|c| project::transform_curve(&into, c))
                            .collect()
                    }
                    Some(source) => {
                        let problem = source.problem.clone().unwrap_or_default();
                        out.kept += 1;
                        out.messages.push(format!(
                            "{name}: a projection of the assembly keeps its last geometry: \
                             {problem}"
                        ));
                        Vec::new()
                    }
                    None => {
                        out.kept += 1;
                        out.messages.push(format!(
                            "{name}: a projection of the assembly keeps its last geometry: the \
                             assembly gave nothing for it"
                        ));
                        Vec::new()
                    }
                };
                places.push(record.as_followed());
                found.push(curves);
            }
            temp.projections = places;
            let mut curves = found.into_iter();
            let followed = project::follow_links(&temp, &frame, &mut |_| {
                Ok(curves.next().unwrap_or_default())
            })
            .map_err(|e| invalid(format!("{name}: {e}")))?;
            for report in &followed.reports {
                if report.lost {
                    continue; // said above with its reason
                }
                if report.kept {
                    out.kept += 1;
                    out.messages.push(format!(
                        "{name}: a projection of the assembly no longer matches its source's \
                         curves, so it keeps its last geometry"
                    ));
                } else if !report.unfollowed.is_empty() {
                    out.kept += 1;
                    out.messages.push(format!(
                        "{name}: curves of a projection of the assembly found nothing like them \
                         in its source and keep their last geometry"
                    ));
                }
            }
            let mut updated = followed.def.unwrap_or(temp);
            updated.projections = start.projections.clone();
            updated.assembly_projections = records;
            if updated == start {
                continue;
            }
            let position = next.require(entry.uid)?;
            let uid = entry.uid;
            next.features[position] = Arc::new(FeatureEntry {
                def: FeatureDef::Sketch(updated),
                ..entry
            });
            out.updated.push(uid);
        }
        if out.updated.is_empty() {
            if out.messages.is_empty() {
                out.messages
                    .push("the projections of the assembly are up to date".to_owned());
            }
            return Ok(out);
        }
        let label = if repair {
            "Repair Assembly Projections"
        } else {
            "Update Assembly Projections"
        };
        self.apply(move |state| {
            *state = next;
            Ok((label.to_owned(), ()))
        })?;
        out.label = Some(label.to_owned());
        Ok(out)
    }
}

/// The name `holder` gives the face or edge `name` names in `shown`, a
/// moved copy of `holder` with its faces and edges in the same order
/// (mitcad#3496); None for a vertex, or when the two do not list as many.
fn holder_name<K: Kernel>(
    kernel: &K,
    shown: &K::Shape,
    holder: &K::Shape,
    name: &TopoName,
) -> Option<TopoName> {
    let text = name.to_string();
    let there = match name {
        TopoName::Face(_) => {
            let shown = kernel.faces(shown).ok()?;
            let theirs = kernel.faces(holder).ok()?;
            if shown.len() != theirs.len() {
                return None;
            }
            let k = shown.iter().position(|f| f.names.contains(&text))?;
            theirs.get(k)?.names.first()?.clone()
        }
        TopoName::Edge(_) => {
            let shown = kernel.edges(shown).ok()?;
            let theirs = kernel.edges(holder).ok()?;
            if shown.len() != theirs.len() {
                return None;
            }
            let k = shown
                .iter()
                .position(|e| e.name.as_deref() == Some(text.as_str()))?;
            theirs.get(k)?.name.clone()?
        }
        TopoName::Vertex(_) => return None,
    };
    there.parse().ok()
}
