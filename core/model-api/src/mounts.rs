// SPDX-License-Identifier: MIT
//! Queries of mount frames and of placing a part by one (mitcad#525;
//! `reference/linked-designs.md`, "Mount frames"): the frames of an occurrence's part, a
//! placement's preview and its shape. Placing is `insert_component` with
//! `mount` (`components.rs`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::libraries::LibraryInput;
use mitcad_model::assembly::{matrix_rows, matrix4};
use mitcad_model::features::joint::MountSpec;
use mitcad_model::features::{OccurrencePath, ValueInput};
use mitcad_model::internal::joints::{find_path_from, frame_parts, path_component};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{
    Document, Inserted, MountInput, MountOptions, MountPlan, MountSource, MountThread,
    MountThreadSide, PlacedLook,
};

/// `mount_frames`: the frames of an occurrence's part (a path from the
/// active component; empty: the active component's own).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MountFramesQuery {
    #[serde(default)]
    occurrence: String,
}

/// `mount_preview`: `insert_component`'s fields; `parameters` and `config`
/// configure the part as the insert would; `link`, `name`, `transform` and
/// `show_origins` are taken and not used; `modeled_threads`: its threads
/// modeled as the insert would have them, and how many stay cosmetic
/// (mitcad#7715); `looks`: what its bodies show too; `sizes`: which frames'
/// size a hole can choose; `properties`: its volume too.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MountPreviewQuery {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    library: Option<LibraryInput>,
    #[serde(default)]
    base: Option<String>,
    #[serde(default)]
    mount: Option<MountInput>,
    #[serde(default)]
    parameters: Option<BTreeMap<String, ValueInput>>,
    #[serde(default)]
    config: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    link: Option<bool>,
    #[serde(default)]
    #[allow(dead_code)]
    name: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    transform: Option<Value>,
    /// The new component's origins shown (mitcad#3997): taken, not used.
    #[serde(default)]
    #[allow(dead_code)]
    show_origins: Option<bool>,
    /// Also what each body of the part shows once placed (mitcad#6717).
    #[serde(default)]
    looks: bool,
    /// Also the frames whose size a hole can choose (mitcad#6920).
    #[serde(default)]
    sizes: bool,
    /// Modeled Threads (mitcad#6716) as the insert makes them.
    #[serde(default)]
    modeled_threads: bool,
    /// Also the volume of its bodies (mitcad#7715).
    #[serde(default)]
    properties: bool,
}

/// Refuses Modeled Threads for a design file (`library` false): it is a
/// choice of library components.
pub(crate) fn check_threads_of_library(modeled: bool, library: bool) -> Result<(), ApiError> {
    if modeled && !library {
        return Err(ApiError(
            "`modeled_threads` is a choice of library components: the threads of a design file \
             are changed in the file"
                .to_owned(),
        ));
    }
    Ok(())
}

/// An answer's `cosmetic_threads` (mitcad#7715): how many threads of a
/// component stay cosmetic though Modeled Threads is on, and in
/// `cosmetic_threads_message` what a person reads when any do. Neither is
/// there while the choice is off (`count` None).
pub(crate) fn tell_cosmetic_threads(value: &mut Value, count: Option<usize>) {
    let Some(count) = count else {
        return;
    };
    value["cosmetic_threads"] = json!(count);
    if let Some(text) = mitcad_model::modeled_threads::kept_text(count) {
        value["cosmetic_threads_message"] = json!(text);
    }
}

fn frame_json(frame: &Transform) -> Value {
    let [origin, x_axis, y_axis, z_axis] = frame_parts(frame);
    json!({"origin": origin, "x_axis": x_axis, "y_axis": y_axis, "z_axis": z_axis})
}

/// A mount as the answers give it: `name`, `kind`, `joint` and a grid's
/// or foot's `pitch`, `cells`, `footprint`, `height`, a threaded end's
/// `thread` (mitcad#6756), the numbers its
/// values give with the design's parameters now (mitcad#2691,
/// mitcad#2949), a grid's `system` and a foot's `systems`, their names
/// (mitcad#3997).
pub(crate) fn spec_json(spec: &MountSpec) -> Value {
    let mut value = json!({"name": spec.name, "kind": spec.kind.as_str(),
                           "joint": spec.joint.as_str()});
    if let Some(pitch) = spec.pitch_mm() {
        value["pitch"] = json!(pitch);
    }
    if let Some(cells) = spec.cell_counts() {
        value["cells"] = json!(cells);
    }
    if let Some(footprint) = spec.footprint_counts() {
        value["footprint"] = json!(footprint);
    }
    if let Some(height) = spec.height_mm() {
        value["height"] = json!(height);
    }
    if let Some(system) = spec.system_name() {
        value["system"] = json!(system);
    }
    if spec.systems.is_some() {
        value["systems"] = json!(spec.system_names());
    }
    // A hole's diameter (mitcad#4345).
    if let Some(diameter) = spec.diameter_mm() {
        value["diameter"] = json!(diameter);
    }
    // A threaded end (mitcad#6756).
    if let Some(thread) = &spec.thread {
        value["thread"] = thread_json(thread);
    }
    // A ring's or a key's groove (mitcad#6397).
    if let Some(groove) = &spec.groove {
        value["groove"] = json!(groove);
    }
    // A pipe end (mitcad#7161).
    if let Some(port) = &spec.port {
        value["port"] = json!(port);
    }
    value
}

/// A connection point's threaded end (mitcad#6756): its `side`, its size
/// where it is known (`designation` and `standard`, or `major_diameter` and
/// `pitch` of a size of no table), the usable `length`, its `shoulder` or
/// `rim` along the frame's z, and its `gap` when it gives one.
fn thread_json(thread: &MountThread) -> Value {
    let mut value = json!({"side": thread.side.as_str(), "length": thread.length_mm()});
    if let Some(designation) = thread.designation_name() {
        value["designation"] = json!(designation);
    }
    let nominal = thread.nominal();
    if let Some(standard) = thread.standard.or(nominal.as_ref().map(|n| n.basis)) {
        value["standard"] = json!(standard);
    }
    if let Some(nominal) = &nominal {
        value["major_diameter"] = json!(nominal.major);
        value["pitch"] = json!(nominal.pitch);
        if nominal.starts > 1 {
            value["starts"] = json!(nominal.starts);
        }
    }
    if !thread.right_handed {
        value["right_handed"] = json!(false);
    }
    if thread.through {
        value["through"] = json!(true);
    }
    match thread.side {
        MountThreadSide::Outside => value["shoulder"] = json!(thread.shoulder_mm()),
        MountThreadSide::Inside => value["rim"] = json!(thread.rim_mm().unwrap_or(0.0)),
    }
    if let Some(gap) = thread.gap_mm() {
        value["gap"] = json!(gap);
    }
    value
}

/// A plan's fields: the part's frame, its kind and joint, the target, where
/// the frame goes (`at`, in the design), the new occurrence's placement
/// (rows, in the active component) and in the design (`world`), and a grid
/// placement's cells; `frame_choice` why that frame, when it was MitCad's to
/// choose.
pub(crate) fn plan_fields<K: Kernel>(
    doc: &Document<K>,
    plan: &MountPlan,
    host: &Transform,
) -> Map<String, Value> {
    let a = doc.assembly();
    let mut out = Map::new();
    out.insert("frame".to_owned(), json!(plan.frame));
    out.insert("kind".to_owned(), json!(plan.kind.as_str()));
    out.insert("joint".to_owned(), json!(plan.joint.as_str()));
    out.insert(
        "target".to_owned(),
        json!({"occurrence": a.path_name(&plan.target.occurrence.0),
               "path": plan.target.occurrence,
               "geometry": plan.target.geometry,
               "frame_override": plan.target.frame_override,
               "name": plan.target_name}),
    );
    // The hole's (or shaft's) mount frame it goes on and its diameter
    // (mitcad#6398).
    if let Some(frame) = &plan.target_frame {
        out["target"]["frame"] = json!(frame);
    }
    if let Some(diameter) = plan.target_diameter {
        out["target"]["diameter"] = json!(diameter);
    }
    // Why this frame was taken, when the one that fits was asked for
    // (mitcad#7310), with the thread or the diameter there that chose it and,
    // when it is not what was picked, the place: the hole's rim in a collar.
    if let Some(chosen) = &plan.chosen {
        let mut why = json!({"by": chosen.by.as_str()});
        if let Some(thread) = &chosen.thread {
            why["thread"] = json!(thread);
        }
        if let Some(diameter) = chosen.diameter {
            why["diameter"] = json!(diameter);
        }
        if let Some(place) = &chosen.place {
            why["place"] = json!(place);
        }
        out.insert("frame_choice".to_owned(), why);
    }
    // Its threaded end in the target's (mitcad#6756).
    if let Some(seat) = &plan.seat {
        out.insert("threads".to_owned(), super::joints::seat_json(seat));
    }
    // The size the hole chose, by its thread or its diameter: the row and
    // the options set, and which hole; or why it chose none.
    if let Some(problem) = &plan.size_problem {
        out.insert("size_problem".to_owned(), json!(problem));
    }
    if let Some(size) = &plan.size {
        let options: Map<String, Value> = size
            .options
            .iter()
            .map(|(name, text)| (name.clone(), json!(text)))
            .collect();
        let mut chosen = json!({"by": size.by.as_str(), "hole": size.hole,
                                "diameter": size.diameter, "config": size.config,
                                "options": options});
        if let Some(thread) = &size.thread {
            chosen["thread"] = json!(thread);
        }
        if let Some(from) = &size.from {
            chosen["from"] = json!({"occurrence": from.occurrence, "name": from.name});
        }
        out.insert("size".to_owned(), chosen);
    }
    out.insert("at".to_owned(), frame_json(&host.after(&plan.at)));
    out.insert("placement".to_owned(), json!(matrix_rows(&plan.placement)));
    out.insert(
        "world".to_owned(),
        json!(matrix4(&host.after(&plan.placement))),
    );
    let grid = match &plan.grid {
        Some(g) => {
            let covers: Vec<[u32; 2]> = (g.cell[0]..g.cell[0] + g.footprint[0])
                .flat_map(|i| (g.cell[1]..g.cell[1] + g.footprint[1]).map(move |j| [i, j]))
                .collect();
            json!({"feature": g.feature, "occurrence": a.path_name(&g.path),
                   "path": OccurrencePath(g.path.clone()), "pitch": g.pitch, "cells": g.cells,
                   "cell": g.cell, "footprint": g.footprint, "turns": g.turns,
                   "covers": covers, "height": g.height, "part_height": g.part_height})
        }
        None => Value::Null,
    };
    out.insert("grid".to_owned(), grid);
    // An edge placement's target frame and cell (mitcad#3997).
    let edge = match &plan.edge {
        // Where its cells are, in the design, for the zones drawn along
        // it: the first's centre, the ways along and across, the pitch.
        Some(e) => json!({"frame": e.frame, "feature": e.feature,
                          "occurrence": a.path_name(&e.path),
                          "path": OccurrencePath(e.path.clone()), "cell": e.cell,
                          "cells": e.cells, "shift": e.shift,
                          "start": host.apply_point(e.start),
                          "along": host.apply_vector(e.along),
                          "across": host.apply_vector(e.across), "pitch": e.pitch}),
        None => Value::Null,
    };
    out.insert("edge".to_owned(), edge);
    // The shaft groove a ring or a key goes into (mitcad#6397): its feature
    // and the size and length the part's options follow.
    let groove = match &plan.groove {
        Some(g) => json!({"feature": g.feature, "name": g.name,
                          "standard": g.standard, "size": g.size, "length": g.length}),
        None => Value::Null,
    };
    out.insert("groove".to_owned(), groove);
    out
}

/// `insert_component`'s answer of what it made: the new component's mount
/// frames and, placed by one, the joint and the plan.
pub(crate) fn inserted_json<K: Kernel>(doc: &Document<K>, inserted: &Inserted) -> Value {
    let a = doc.assembly();
    let frames: Vec<Value> = inserted
        .frames
        .iter()
        .map(|f| {
            let mut path = vec![inserted.occurrence];
            path.extend(f.path.iter().copied());
            let mut value = spec_json(&f.spec);
            value["feature"] = json!(f.feature);
            value["occurrence"] = json!(a.path_name(&path));
            value
        })
        .collect();
    let mut value = json!({
        "component": inserted.component,
        "occurrence": inserted.occurrence,
        "name": a.name(inserted.component),
        "bodies": doc.component_bodies(inserted.component),
        "frames": frames,
        "joint": inserted.joint,
        "joint_name": inserted.joint.and_then(|j| doc.feature(j)).map(|f| f.name.clone()),
    });
    if let Some(plan) = &inserted.plan {
        let host = doc.host_world_on(&plan.target.occurrence.0);
        value["mount"] = Value::Object(plan_fields(doc, plan, &host));
    }
    // Inserted with options (mitcad#801).
    if doc.component_options(inserted.component).is_some() {
        value["moves"] = json!(
            inserted
                .moves
                .iter()
                .map(mitcad_model::part_options::OptionMove::json)
                .collect::<Vec<_>>()
        );
        value["refused"] = inserted
            .broken
            .as_ref()
            .map_or(Value::Null, mitcad_model::part_options::BrokenRule::json);
        // Another occurrence of a component the design has in those
        // values (mitcad#2691).
        value["reused"] = json!(inserted.reused);
    }
    // A part of a library design of several parts (mitcad#2909): its id,
    // and the parts inserted with it, each as this answer gives one.
    if let Some(part) = a
        .component(inserted.component)
        .and_then(|c| c.library.as_ref())
        .and_then(|l| l.part.as_ref())
    {
        value["part"] = json!(part.id);
    }
    if !inserted.others.is_empty() {
        value["together"] = Value::Array(
            inserted
                .others
                .iter()
                .map(|other| inserted_json(doc, other))
                .collect(),
        );
    }
    value
}

/// `mount_preview`'s `looks` (mitcad#6717): per body its `appearance` (null:
/// the default look) and its painted `faces`, each appearance with the
/// faces' places among the body's faces, and its own `grain` direction when
/// it has one (mitcad#7659).
fn looks_json<K: Kernel>(doc: &Document<K>, looks: &[PlacedLook]) -> Value {
    looks
        .iter()
        .map(|look| {
            let faces: Vec<Value> = look
                .faces
                .iter()
                .map(|(a, faces)| {
                    json!({"appearance": doc.placed_appearance_json(a), "faces": faces})
                })
                .collect();
            let mut value = json!({
                "appearance": look.appearance.as_ref().map(|a| doc.placed_appearance_json(a)),
                "faces": faces,
            });
            if let Some(grain) = look.grain {
                value["grain"] = json!(grain);
            }
            value
        })
        .collect()
}

/// What a preview reads: a library part or a file (with the folder of a
/// relative path), and the placement.
struct PreviewParts {
    part: Option<mitcad_model::LibraryPart>,
    path: String,
    base: Option<PathBuf>,
    mount: Option<MountInput>,
    parameters: Option<BTreeMap<String, ValueInput>>,
    config: Option<String>,
    modeled_threads: bool,
}

impl PreviewParts {
    /// The options it is inserted with: with `parameters` or `config`
    /// (`parameters: {}` with a row alone), as `insert_component`.
    fn options(&self) -> Option<MountOptions<'_>> {
        static NONE: BTreeMap<String, ValueInput> = BTreeMap::new();
        if self.parameters.is_none() && self.config.is_none() {
            return None;
        }
        Some(MountOptions {
            parameters: self.parameters.as_ref().unwrap_or(&NONE),
            config: self.config.as_deref(),
        })
    }

    fn source(&self) -> MountSource<'_> {
        match &self.part {
            Some(part) => MountSource::Library(part),
            None => MountSource::File {
                path: &self.path,
                base: self.base.as_deref(),
            },
        }
    }
}

impl MountPreviewQuery {
    fn parts(self) -> Result<PreviewParts, ApiError> {
        check_threads_of_library(self.modeled_threads, self.library.is_some())?;
        let (part, path) = match (self.path, self.library) {
            (Some(path), None) => (None, path),
            (None, Some(library)) => (Some(library.part()), String::new()),
            _ => {
                return Err(ApiError(
                    "a mount preview needs a path or a library part, not both".to_owned(),
                ));
            }
        };
        Ok(PreviewParts {
            part,
            path,
            base: self.base.map(PathBuf::from),
            mount: self.mount,
            parameters: self.parameters,
            config: self.config,
            modeled_threads: self.modeled_threads,
        })
    }
}

/// The document's methods of this module used across the model, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(crate) trait MountsCrateOps<K: Kernel> {
    /// `mount_frames` (see [`MountFramesQuery`]).
    fn mount_frames_json(&self, query: &MountFramesQuery) -> Result<Value, ApiError>;

    /// `mount_preview` (see [`MountPreviewQuery`]): the part's name and
    /// mount frames (in its own coordinates) and, with `mount`, what the
    /// placement would do, or `problems` with why it cannot be.
    fn mount_preview_json(&self, query: MountPreviewQuery) -> Result<Value, ApiError>;

    /// `analysis_shape` with `{"shape": "mount_preview", ...}`: the part's
    /// bodies where the placement puts them, in the design's coordinates;
    /// without `mount` where the insert drops it in (at the origin).
    fn mount_preview_shape(&self, fields: Map<String, Value>)
    -> Result<Option<K::Shape>, ApiError>;
}

impl<K: Kernel> MountsCrateOps<K> for Document<K> {
    fn mount_frames_json(&self, query: &MountFramesQuery) -> Result<Value, ApiError> {
        let a = self.assembly();
        let host = a.active;
        let path = find_path_from(a, host, &query.occurrence).ok_or_else(|| {
            ApiError(format!(
                "no occurrence {} in {}",
                query.occurrence,
                a.name(host)
            ))
        })?;
        let component = path_component(a, host, &path).map_err(ApiError)?;
        // Seen from the root, so that every flexible occurrence on the way
        // has what it moves where its joints stand now (mitcad#7891).
        let mut seen = self.host_path();
        seen.extend(path.iter().copied());
        let world = self.path_transform(&seen);
        let frames: Vec<Value> = self
            .frames_in(&seen, component)
            .iter()
            .map(|f| {
                let mut full = path.clone();
                full.extend(f.frame.path.iter().copied());
                let mut value = spec_json(&f.frame.spec);
                value["feature"] = json!(f.frame.feature);
                value["name_of_feature"] = json!(self.feature(f.frame.feature).map(|e| &e.name));
                value["occurrence"] = json!(a.path_name(&full));
                value["path"] = json!(OccurrencePath(full));
                value["frame"] = frame_json(&world.after(&f.at));
                value
            })
            .collect();
        Ok(json!({"component": component, "frames": frames}))
    }

    fn mount_preview_json(&self, query: MountPreviewQuery) -> Result<Value, ApiError> {
        let with_looks = query.looks;
        let with_sizes = query.sizes;
        let with_properties = query.properties;
        let parts = query.parts()?;
        let preview = self.mount_preview(
            parts.source(),
            parts.options(),
            parts.mount.as_ref(),
            with_looks,
            parts.modeled_threads,
        )?;
        let frames: Vec<Value> = preview
            .frames
            .iter()
            .map(|(spec, at)| {
                let mut value = spec_json(spec);
                value["frame"] = frame_json(at);
                value
            })
            .collect();
        let mut value = json!({"name": preview.name, "frames": frames, "problems": []});
        if with_looks {
            value["looks"] = looks_json(self, &preview.looks);
        }
        tell_cosmetic_threads(&mut value, preview.cosmetic_threads);
        // Its bodies as they are placed; the volume is the same anywhere.
        if with_properties {
            let shapes = self.mount_preview_shapes(
                parts.source(),
                parts.options(),
                parts.mount.as_ref(),
                parts.modeled_threads,
            )?;
            let mut volume = 0.0;
            for shape in &shapes {
                volume += self
                    .kernel()
                    .mass_properties(shape)
                    .map_err(|e| ApiError(e.to_string()))?
                    .volume;
            }
            value["volume"] = json!(volume);
        }
        // The frames whose size a hole can choose (mitcad#6920), by its
        // thread too or by its diameter alone, and the options that set it.
        if with_sizes {
            let sized: Map<String, Value> = self
                .sized_frames(parts.source(), parts.options())?
                .into_iter()
                .map(|sized| {
                    let how = json!({"by": sized.by.as_str(), "options": sized.options});
                    (sized.frame, how)
                })
                .collect();
            value["sizes"] = Value::Object(sized);
        }
        // A foot aimed at a grid (mitcad#3997): its cells for Place
        // Component to draw, fitting or not, in the design.
        if let Some(zones) = &preview.zones {
            let at = preview.host.after(&zones.frame);
            let [origin, x_axis, y_axis, z_axis] = frame_parts(&at);
            value["zones"] = json!({"origin": origin, "x_axis": x_axis, "y_axis": y_axis,
                                    "z_axis": z_axis, "pitch": zones.pitch, "cells": zones.cells,
                                    "cell": zones.cell, "footprint": zones.footprint,
                                    "taken": zones.taken, "problem": zones.problem,
                                    "fits_system": zones.fits_system});
        }
        match &preview.plan {
            None => {}
            Some(Err(problem)) => value["problems"] = json!([problem]),
            Some(Ok(plan)) => {
                if let Value::Object(fields) = &mut value {
                    fields.extend(plan_fields(self, plan, &preview.host));
                }
            }
        }
        Ok(value)
    }

    fn mount_preview_shape(
        &self,
        fields: Map<String, Value>,
    ) -> Result<Option<K::Shape>, ApiError> {
        let query: MountPreviewQuery = super::parse(Value::Object(fields), "mount_preview")?;
        let parts = query.parts()?;
        // Without `mount`: where the insert drops it, at the origin.
        let mut shapes = self.mount_preview_shapes(
            parts.source(),
            parts.options(),
            parts.mount.as_ref(),
            parts.modeled_threads,
        )?;
        Ok(match shapes.len() {
            0 => None,
            1 => shapes.pop(),
            _ => Some(
                self.kernel()
                    .compound(&shapes)
                    .map_err(|e| ApiError(e.to_string()))?,
            ),
        })
    }
}
