// SPDX-License-Identifier: MIT
//! The file's features as Mitcad features (the table in
//! `reference/import-export.md`, *.solidcraft import*). Each feature's inputs are its
//! slots' parameters; references by point are found on the bodies
//! ([`super::refs`]); bodies by the file's names.

use std::collections::BTreeMap;

use mitcad_model::{BodyUid, ComponentUid, FeatureUid, Kernel};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::inputs::{self, Kind};
use mitcad_solidcraft::kinds::{self as k, Direction, ExtrudeConvention, Operation};
use serde_json::{Value, json};

use super::later_formats as later;
use super::planes::Frame;
use super::{Importer, MapResult, Mapped, NotMapped};
use mitcad_import_base::geom::{cross, dot, sub, unit};

impl<K: Kernel> Importer<'_, '_, K> {
    /// The middle of the box round these bodies as they are now
    /// (SolidCraft's `bodies_centre`).
    pub(super) fn middle_of(&self, names: &[String]) -> Result<[f64; 3], String> {
        let mut around: Option<([f64; 3], [f64; 3])> = None;
        for name in names {
            let shape = self
                .doc
                .body_shape(self.body(name)?)
                .ok_or("a body it works on is gone")?;
            let b = self
                .doc
                .kernel()
                .bounding_box(shape)
                .map_err(|e| e.to_string())?
                .ok_or("a body it works on has no size")?;
            around = Some(match around {
                None => (b.min, b.max),
                Some((lo, hi)) => (
                    std::array::from_fn(|i| lo[i].min(b.min[i])),
                    std::array::from_fn(|i| hi[i].max(b.max[i])),
                ),
            });
        }
        let (lo, hi) = around.ok_or("it names no bodies")?;
        Ok(std::array::from_fn(|i| (lo[i] + hi[i]) / 2.0))
    }

    /// The parameter name and expression of the input at `pointer`.
    pub(super) fn input(&self, f: &Feature, pointer: &str) -> (Option<String>, Option<String>) {
        let ins = inputs::inputs(&f.def);
        match ins.iter().position(|i| i.pointer == pointer) {
            Some(k) => (
                f.param_names.get(k).filter(|n| !n.is_empty()).cloned(),
                Some(ins[k].expr.clone()),
            ),
            None => (None, f.def.pointer(pointer).and_then(inputs::expr_text)),
        }
    }

    /// What the input at `pointer` wants. A value the feature walk does not
    /// list is read as it is written.
    pub(super) fn input_kind(&self, f: &Feature, pointer: &str) -> Kind {
        inputs::inputs(&f.def)
            .iter()
            .find(|i| i.pointer == pointer)
            .map_or(Kind::Unitless, |i| i.kind)
    }

    /// The slot value of the input at `pointer`.
    pub(super) fn slot(&mut self, f: &Feature, pointer: &str) -> Result<String, String> {
        let (name, expr) = self.input(f, pointer);
        let expr = expr.ok_or_else(|| format!("{} has no {pointer}", f.name))?;
        let kind = self.input_kind(f, pointer);
        self.params.slot(self.doc, name.as_deref(), &expr, kind)
    }

    /// The slot value of the input at `pointer` through `g` (Mitcad's
    /// slot means `g` of the file's value).
    pub(super) fn slot_of(
        &mut self,
        f: &Feature,
        pointer: &str,
        g: impl Fn(&str) -> String,
    ) -> Result<String, String> {
        let (name, expr) = self.input(f, pointer);
        let expr = expr.ok_or_else(|| format!("{} has no {pointer}", f.name))?;
        let kind = self.input_kind(f, pointer);
        self.params
            .slot_of(self.doc, name.as_deref(), &expr, kind, g)
    }

    /// The value of an expression now (mm, radians).
    pub(super) fn eval(&mut self, expr: &str, kind: Kind) -> Result<f64, String> {
        self.params.value(self.doc, expr, kind)
    }

    /// Bodies by the file's names, as Mitcad ids.
    pub(super) fn body_ids(&self, names: &[String]) -> Result<Vec<String>, String> {
        names
            .iter()
            .filter(|n| n.as_str() != "*")
            .map(|n| self.body(n).map(|b| b.to_string()))
            .collect()
    }

    /// The Mitcad features of the file's features by id (a pattern's or a
    /// mirror's seeds; 0 is a name an older design's upgrade found no
    /// feature for).
    pub(super) fn features_of(&self, ids: &[u64]) -> Result<Vec<String>, String> {
        ids.iter()
            .map(|id| {
                let f = self.design.feature(*id).ok_or_else(|| {
                    format!("it copies feature {id}, which the file does not have")
                })?;
                self.made
                    .get(&f.id)
                    .map(|m| {
                        // A primitive's or a sketch-less feature's hidden
                        // plane is not copied (it has no tool body; a
                        // pattern of it failed, mitcad#3220), unless the
                        // feature made nothing else.
                        let tools: Vec<String> = m
                            .features
                            .iter()
                            .filter(|uid| !self.helpers.contains(uid))
                            .map(ToString::to_string)
                            .collect();
                        if tools.is_empty() {
                            m.features.iter().map(ToString::to_string).collect()
                        } else {
                            tools
                        }
                    })
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| format!("{} did not come in", f.name))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(|v| v.into_iter().flatten().collect())
    }

    /// A feature's operation and participants. A join with nothing to join
    /// (no targets, or only `*`, and no body in its component yet) makes a
    /// new body, as SolidCraft makes it (mitcad#4408); [`map_kind`] notes
    /// it. A join with bodies or with named targets, a cut and an intersect
    /// keep the file's operation.
    pub(super) fn operation(
        &self,
        op: Operation,
        targets: &[String],
        component: ComponentUid,
    ) -> Result<(Value, Value), String> {
        if op == Operation::Join
            && targets.iter().all(|n| n.as_str() == "*")
            && self.component_bodies(component).is_empty()
        {
            NOTHING_TO_JOIN.with(|c| c.set(true));
            return Ok((json!(Operation::NewBody.as_str()), json!([])));
        }
        Ok((json!(op.as_str()), json!(self.body_ids(targets)?)))
    }

    /// The face at a point as a `{"type": "face", ...}` object of an extent.
    pub(super) fn object_at(
        &self,
        component: ComponentUid,
        p: [f64; 3],
        normal: [f64; 3],
        name: Option<&str>,
    ) -> Value {
        match self.face_named(component, None, p, name) {
            Ok((body, face)) => json!({"type": "face", "body": body.to_string(), "face": face}),
            // A vertex or a point: the plane through it across the direction.
            Err(_) => json!({"type": "plane", "plane": {"origin": p, "normal": normal}}),
        }
    }
}

/// The first format whose Join extrudes To Object also joined the body
/// they ran to: designs saved before it get `to_body_apart` as they are
/// read (`third_party/solidcraft/format.rs`, `join_to_body_apart`).
const LEGACY_JOIN_TO_BODY: u32 = 40;

thread_local! {
    pub(crate) static CURRENT:std::cell::RefCell<Option<Feature>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// Set by [`Importer::operation`] when the feature being mapped is a
    /// join with no body to join, made a new body (mitcad#4408).
    static NOTHING_TO_JOIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the feature being mapped is a join made a new body because it
/// has no body to join (mitcad#4408).
fn nothing_to_join() -> bool {
    NOTHING_TO_JOIN.with(std::cell::Cell::get)
}

/// Maps one feature of the file.
pub(super) fn map<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    CURRENT.with(|c| *c.borrow_mut() = Some(f.clone()));
    NOTHING_TO_JOIN.with(|c| c.set(false));
    let result = map_kind(im, f, component);
    if result.is_err() {
        im.params.forget_pending();
    }
    CURRENT.with(|c| *c.borrow_mut() = None);
    NOTHING_TO_JOIN.with(|c| c.set(false));
    result
}

fn map_kind<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    // What the formats after 63 add that MitCad's features do not take
    // (mitcad#7141).
    let mut notes = super::later_formats::check(f)?;
    if f.participants.iter().any(|p| p == "*")
        && !im.design.components.is_empty()
        && matches!(
            f.def.get("operation").and_then(Value::as_str),
            Some("join" | "cut" | "intersect")
        )
    {
        notes.push(
            "reaches only its own component's bodies (the file lets it reach every body)"
                .to_owned(),
        );
    }
    let mut mapped = match f.kind.as_str() {
        "sketch" => im.sketch(f, component)?,
        "extrude" => extrude(im, f, component)?,
        "revolve" => revolve(im, f, component)?,
        "fillet" => fillet(im, f, component)?,
        "chamfer" => chamfer(im, f, component)?,
        "box" | "cylinder" | "sphere" | "torus" | "cone" => primitive(im, f, component)?,
        "combine" => combine(im, f, component)?,
        "construction_plane" => construction_plane(im, f, component)?,
        "construction_axis" => construction_axis(im, f, component)?,
        "construction_point" => construction_point(im, f, component)?,
        "shell" => shell(im, f, component)?,
        "draft" => draft(im, f, component)?,
        "hole" => super::holes::hole(im, f, component)?,
        "thread" => super::threads::thread(im, f, component)?,
        "pattern" => super::patterns::pattern(im, f, component)?,
        "mirror" => super::patterns::mirror(im, f, component)?,
        "move" => move_bodies(im, f, component)?,
        "scale" => scale_bodies(im, f, component)?,
        "align" => align(im, f, component)?,
        "split" => split(im, f, component)?,
        "split_face" => split_face(im, f, component)?,
        "offset_face" | "delete_face" | "replace_face" => face_feature(im, f, component)?,
        "remove" => remove(im, f, component)?,
        "loft" => loft(im, f, component)?,
        "sweep" => sweep(im, f, component)?,
        "pipe" => pipe(im, f, component)?,
        "coil" => coil(im, f, component)?,
        "rib" => rib(im, f, component)?,
        "emboss" => emboss(im, f, component)?,
        "import" => im.import_step(f, component)?,
        "mesh_import" => im.import_meshes(f, component)?,
        "body_transfer" => im.body_transfer(f, component)?,
        // Boundary Fill (mitcad#457).
        "boundary_fill" => boundary_fill(im, f, component)?,
        // Convert Mesh (mitcad#462).
        "mesh_convert" => im.convert_mesh(f, component)?,
        kind if kind.starts_with("sheet_") => im.sheet_feature(f, component)?,
        "bounding_solid" => bounding_solid(im, f, component)?,
        // Patch, Stitch and Thicken (mitcad#456).
        "patch" | "stitch" | "thicken" => im.surface_feature(f, component)?,
        // Surface modelling (mitcad#455).
        "surface_extrude" | "surface_revolve" | "surface_sweep" | "surface_loft"
        | "surface_offset" | "surface_ruled" | "surface_extend" | "surface_trim"
        | "surface_untrim" | "surface_blend" | "surface_boundary" | "surface_network"
        | "surface_match" | "surface_fair" | "unstitch" | "reverse_normal" => {
            im.surface_modelling(f, component)?
        }
        // Plastic part features (mitcad#459).
        "boss" => super::plastic::boss(im, f, component)?,
        "lip" => super::plastic::lip(im, f, component)?,
        "snap_fit" => super::plastic::snap_fit(im, f, component)?,
        "rest" => super::plastic::rest(im, f, component)?,
        // Kinds of the later formats (mitcad#1331) MitCad has no feature
        // for: placeholders with the reason (a cone is MitCad's own since
        // mitcad#2239, above).
        // One Pipe or Sweep per line (mitcad#2157).
        "frame_member" => im.frame_member(f, component)?,
        "repair" => {
            return Err(NotMapped::Unmapped(
                "MitCad has no Repair Part feature (faces rebuilt, free edges sewn, holes patched)"
                    .to_owned(),
            ));
        }
        // Frame members' end caps (mitcad#2243).
        "frame_end_cap" => im.frame_end_cap(f, component)?,
        // Cell grids (mitcad#2238).
        "cell_grid" => cell_grid(im, f, component)?,
        // Living hinges (format 93, mitcad#7214).
        "living_hinge" => living_hinge(im, f, component)?,
        // Captured positions (format 69, mitcad#5520).
        "capture_position" => im.capture_position(f, component)?,
        // The kinds of the formats after 63 (mitcad#7141).
        "dogbone" => super::new_kinds::dogbone(im, f, component)?,
        "finger_joint" => super::new_kinds::finger_joint(im, f, component)?,
        "transform_face" => super::new_kinds::transform_face(im, f, component)?,
        "vertex_chamfer" => super::new_kinds::vertex_chamfer(im, f, component)?,
        "surface_midsurface" => super::new_kinds::midsurface(im, f, component)?,
        "surface_rebuild" => super::new_kinds::rebuild_surface(im, f, component)?,
        "wedge" => super::new_kinds::wedge(im, f, component)?,
        "form" => super::new_kinds::form(im, f, component)?,
        "parting_draft" => super::new_kinds::parting_draft(im, f, component)?,
        kind if super::new_kinds::reason(kind).is_some() => {
            let why = super::new_kinds::reason(kind).unwrap_or_default();
            return Err(NotMapped::Unmapped(why.to_owned()));
        }
        other if im.report.newer.is_some() => {
            return Err(NotMapped::Unmapped(format!(
                "saved by a newer SolidCraft: a `{other}` feature, which this import does not know"
            )));
        }
        other => {
            return Err(NotMapped::Unmapped(format!(
                "`{other}` is not a feature kind this import knows"
            )));
        }
    };
    // A join with no body to join comes in as a new body (mitcad#4408).
    if nothing_to_join() {
        notes.push("a new body: it has no body to join".to_owned());
    }
    if !notes.is_empty() {
        notes.append(&mut mapped.notes);
        mapped = Mapped::partial(notes);
    }
    Ok(mapped)
}

fn extrude<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let e: k::Extrude = f.typed()?;
    let def = extrude_def(im, f, component, &e, None)?;
    im.add(&def, Some(&f.name), component)?;
    let mut notes = Vec::new();
    // A join that keeps the body it runs to apart and has no other target
    // (mitcad#1603); one with no body to join at all is noted as such
    // (mitcad#4408, in `map_kind`).
    if e.operation == Operation::Join
        && def["operation"] == Operation::NewBody.as_str()
        && !nothing_to_join()
    {
        notes.push(
            "a new body: it keeps the body it runs to apart and has no other body to join"
                .to_owned(),
        );
    }
    // How a taper closes the profile's sharp corners (format 49).
    if let Some(corner) = &e.extent.corner
        && e.extent.taper.is_some()
    {
        notes.push(format!(
            "the taper closes the sharp corners as MitCad does (the file: `{corner}`)"
        ));
    }
    // From Object on a slanted flat face: MitCad starts on the face, as the
    // file does since format 58; a design saved before (`from_level`)
    // started on a plane parallel to the sketch.
    if e.extent.from_level
        && !later::has(f, "/extent/from_ref")
        && let Some(from) = e.extent.from
        && from_face_slanted(im, f, component, &e, from)
    {
        notes.push(
            "it starts on the slanted face it extrudes from, where the file (saved before format 58) starts on a plane parallel to the sketch at the level where the face meets the middle of the profiles"
                .to_owned(),
        );
    }
    // Where the other components stood when its object was picked (format
    // 57): MitCad measures against the placements the file shows.
    if moved_since_picked(
        im.design,
        &im.poses,
        f.component,
        &e.extent.picked_placements,
    ) {
        notes.push(
            "it runs to its object where the components stand now, where the file measures against where they stood when the object was picked"
                .to_owned(),
        );
    }
    Ok(Mapped::partial(notes))
}

/// Whether the face an extrude starts From Object on (at `from`) is a
/// flat face at a slant to the sketch: neither square to the extrusion nor
/// along it.
fn from_face_slanted<K: Kernel>(
    im: &Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
    e: &k::Extrude,
    from: [f64; 3],
) -> bool {
    let Some(sketch) = im.sketches.get(&e.sketch) else {
        return false;
    };
    let normal = sketch.frame.normal();
    let index = usize::from(names_a_face(f, "/extent/to"));
    let Ok((body, face)) = im.face_named(
        component,
        None,
        from,
        f.face_names.get(index).map(String::as_str),
    ) else {
        return false;
    };
    let (Some(shape), Ok(name)) = (
        im.doc.body_shape(body),
        face.parse::<mitcad_model::FaceName>(),
    ) else {
        return false;
    };
    im.doc
        .kernel()
        .face_plane(shape, &name)
        .ok()
        .and_then(|p| unit(p.normal))
        .is_some_and(|n| {
            let c = dot(n, normal).abs();
            c < 1.0 - 1e-9 && c > 1e-9
        })
}

/// Whether the pick at `pointer` of an extrude is a face the file keeps a
/// name of in `face_names`: a pick given as a reference (`<pointer>_ref`)
/// has none.
fn names_a_face(f: &Feature, pointer: &str) -> bool {
    later::point(f, pointer).is_some() && !later::has(f, &format!("{pointer}_ref"))
}

/// Whether a component of `pins` (an extrude's `picked_placements`,
/// relative to its own component `own`) stands elsewhere now.
fn moved_since_picked(
    design: &mitcad_solidcraft::Design,
    poses: &super::captures::Poses,
    own: u64,
    pins: &[Value],
) -> bool {
    use mitcad_solidcraft::document::Mat;
    pins.iter().any(|pin| {
        let Some(component) = pin.get("component").and_then(Value::as_u64) else {
            return false;
        };
        let Ok(placement) = serde_json::from_value::<Mat>(pin["placement"].clone()) else {
            return false;
        };
        moved_since(design, poses, own, component, &placement)
    })
}

/// Whether component `other` stands elsewhere now (at the point of the
/// timeline being mapped, mitcad#5520) than `placement` (relative to
/// component `own`, saved when it was picked) puts it.
pub(super) fn moved_since(
    design: &mitcad_solidcraft::Design,
    poses: &super::captures::Poses,
    own: u64,
    other: u64,
    placement: &mitcad_solidcraft::document::Mat,
) -> bool {
    let then = mitcad_solidcraft::document::mat_mul(&poses.world(design, own), placement);
    let now = poses.world(design, other);
    then.iter()
        .flatten()
        .zip(now.iter().flatten())
        .any(|(a, b)| (a - b).abs() > 1e-6)
}

/// The definition of an extrude; `profiles` instead of the file's
/// selection (a surface extrude's, mitcad#455).
pub(super) fn extrude_def<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
    e: &k::Extrude,
    profiles: Option<Vec<Value>>,
) -> Result<Value, NotMapped> {
    let sketch = im
        .sketches
        .get(&e.sketch)
        .cloned()
        .ok_or("the sketch did not come in")?;
    // A thin extrude's wall follows its curves; its profiles are not used,
    // unless it follows their outline (format 85).
    let (profiles, thin) = match (&e.thin, profiles) {
        (Some(t), _) if later::has(f, "/thin/outline") => {
            let profiles = im.profiles(e.sketch, &e.profiles)?;
            if t.side != k::ThinSide::Center && im.any_has_holes(e.sketch, &profiles) {
                return Err(NotMapped::Unmapped(
                    "a wall to one side of the outline of a profile with holes, which MitCad puts on the other side round the holes"
                        .to_owned(),
                ));
            }
            let mut wall = thin_wall(im, f, t, &sketch)?;
            if let Some(wall) = wall.as_object_mut() {
                wall.remove("curves");
            }
            (profiles, Some(wall))
        }
        (Some(t), _) => (Vec::new(), Some(thin_wall(im, f, t, &sketch)?)),
        (None, Some(profiles)) => (profiles, None),
        (None, None) => (im.profiles(e.sketch, &e.profiles)?, None),
    };
    let normal = sketch.frame.normal();
    let x = &e.extent;
    let taper = match x.taper {
        Some(_) => Some(im.slot(f, "/extent/taper")?),
        None => None,
    };
    let with_taper = |mut v: Value, taper: &Option<String>| {
        if let Some(t) = taper {
            v["taper"] = json!(t);
        }
        v
    };
    let mut flip = false;
    // A negative saved distance turns Through All over, as it turns an
    // entered distance (SolidCraft's `through_all_side`, format 52 on);
    // designs before that carry `through_all_by_direction` and take the
    // side from Direction alone (mitcad#4458). A symmetric one without a
    // second distance goes both ways either way.
    let through_all_turned = x.through_all
        && !x.through_all_by_direction
        && im
            .eval(x.distance.as_str(), Kind::Length)
            .is_ok_and(|d| d < 0.0);
    // The object it runs to: a reference found again (format 72), else the
    // face or point at the file's pick.
    let to = match x.to {
        Some(to) => {
            let object = match im.object_ref(f, "/extent/to_ref", component)? {
                Some(object) => object,
                None => im.object_at(
                    component,
                    to,
                    normal,
                    f.face_names.first().map(String::as_str),
                ),
            };
            Some((to, object))
        }
        None => None,
    };
    let to_next = later::has(f, "/extent/to_next");
    // The taper again, for a second side: side one's slot makes its
    // parameter (`d7 = 2 deg`, side one's slots map first), side two names
    // it (mitcad#4407: a second `d7 = …` is refused as a duplicate).
    let taper_again = taper
        .as_ref()
        .map(|t| t.split_once(" = ").map_or(t.clone(), |(n, _)| n.to_owned()));
    let through_all2 = later::has(f, "/extent/through_all2");
    let to2 = later::point(f, "/extent/to2");
    let extent = if x.distance2.is_some() || through_all2 || to2.is_some() {
        // Two sides (GitHub mitcad/Mitcad#1533): the first the way Direction
        // gives (turned over by a negative saved distance of Through All, or
        // towards its object), the second the other way, a negative distance
        // turned over to the first side's side, as SolidCraft reads it: MitCad's
        // signed sides. A symmetric direction with a second side is no
        // longer symmetric: its first side goes along the normal.
        flip = x.direction == Direction::Negative;
        let mut signed = true;
        let side1 = if let Some((at, object)) = to {
            // The second side goes the other way from where the first went.
            flip = dot(mitcad_import_base::geom::sub(at, sketch.frame.o), normal) < 0.0;
            let mut side = json!({"type": "to_object", "object": object});
            if x.to_offset.is_some() {
                side["offset"] = json!(im.slot(f, "/extent/to_offset")?);
            }
            side
        } else if x.through_all {
            flip = flip != through_all_turned;
            json!({"type": "through_all"})
        } else if to_next {
            json!({"type": "to_next"})
        } else {
            if x.second_follows_first {
                // Designs before format 51: the first side goes where its sign
                // sends it, the second to the other side of it, each by its
                // distance's size (MitCad's unsigned sides).
                let first = im.eval(x.distance.as_str(), Kind::Length)?;
                flip = flip != (first < 0.0);
                signed = false;
            }
            // Format 51: Direction fixes the sides and a sign turns only
            // its own side over, as MitCad's signed sides (mitcad#765).
            json!({"type": "distance", "distance": im.slot(f, "/extent/distance")?})
        };
        let side2 = if through_all2 {
            json!({"type": "through_all"})
        } else if let Some(at) = to2 {
            let index = usize::from(names_a_face(f, "/extent/to"))
                + usize::from(names_a_face(f, "/extent/from"));
            let object = match im.object_ref(f, "/extent/to2_ref", component)? {
                Some(object) => object,
                None => im.object_at(
                    component,
                    at,
                    normal,
                    f.face_names.get(index).map(String::as_str),
                ),
            };
            let mut side = json!({"type": "to_object", "object": object});
            if later::has(f, "/extent/to_offset2") {
                side["offset"] = json!(im.slot(f, "/extent/to_offset2")?);
            }
            side
        } else {
            json!({"type": "distance", "distance": im.slot(f, "/extent/distance2")?})
        };
        // Side two takes a taper of its own (format 75), else the same.
        let taper2 = if later::has(f, "/extent/taper2") {
            Some(im.slot(f, "/extent/taper2")?)
        } else {
            taper_again
        };
        let mut two = json!({"type": "two_sides",
            "side1": with_taper(side1, &taper),
            "side2": with_taper(side2, &taper2)});
        if signed {
            two["signed"] = json!(true);
        }
        two
    } else if x.through_all {
        match x.direction {
            Direction::Symmetric => {
                with_taper(json!({"type": "through_all", "both_sides": true}), &taper)
            }
            Direction::Negative => {
                flip = !through_all_turned;
                with_taper(json!({"type": "through_all"}), &taper)
            }
            Direction::Positive => {
                flip = through_all_turned;
                with_taper(json!({"type": "through_all"}), &taper)
            }
        }
    } else if let Some((to, object)) = to {
        // Towards the object, whichever way the direction says (SolidCraft
        // extrudes to an object below the sketch too).
        flip = dot(mitcad_import_base::geom::sub(to, sketch.frame.o), normal) < 0.0;
        let mut object = json!({"type": "to_object", "object": object});
        if x.to_offset.is_some() {
            object["offset"] = json!(im.slot(f, "/extent/to_offset")?);
        }
        with_taper(object, &taper)
    } else if to_next {
        // Up to the first material the profile meets (format 85).
        flip = x.direction == Direction::Negative;
        if x.direction == Direction::Symmetric {
            json!({"type": "two_sides",
                "side1": with_taper(json!({"type": "to_next"}), &taper),
                "side2": with_taper(json!({"type": "to_next"}), &taper_again)})
        } else {
            with_taper(json!({"type": "to_next"}), &taper)
        }
    } else {
        let d = im.slot(f, "/extent/distance")?;
        match x.direction {
            Direction::Positive => with_taper(json!({"type": "distance", "distance": d}), &taper),
            Direction::Negative => {
                flip = true;
                with_taper(json!({"type": "distance", "distance": d}), &taper)
            }
            Direction::Symmetric => with_taper(
                json!({"type": "symmetric", "distance": d,
                    "full_length": x.convention == ExtrudeConvention::TotalDistance}),
                &taper,
            ),
        }
    };
    let (mut operation, mut participants) = im.operation(e.operation, &e.targets, component)?;
    // A Join To Object that keeps the body it runs to apart, in a design
    // saved before format 40 (the field its upgrade step sets): only its
    // targets take the tool, the body it runs to not even when it is one
    // of them (mitcad#1603). Not when it has no body to join, which is a
    // new body already (mitcad#4408). A design that saved the field itself
    // (format 49 and later) keeps the body it runs to out of what the join
    // reaches besides its targets: its targets, that body among them when
    // it is one, and without targets its component's bodies take the tool
    // (SolidCraft's `boolean_targets` and the `to_body` of its extrude,
    // `crates/doc/src/eval.rs`), which is what MitCad's participants give
    // (mitcad#5520).
    if x.to_body_apart
        && im.report.format < LEGACY_JOIN_TO_BODY
        && e.operation == Operation::Join
        && operation == Operation::Join.as_str()
        && let Some(to) = x.to
        && let Ok((apart, _)) = im.face_named(
            component,
            None,
            to,
            f.face_names.first().map(String::as_str),
        )
    {
        let targets: Vec<BodyUid> = if e.targets.is_empty() {
            im.component_bodies(component)
        } else {
            e.targets
                .iter()
                .filter(|n| n.as_str() != "*")
                .map(|n| im.body(n))
                .collect::<Result<_, _>>()?
        };
        let joined: Vec<String> = targets
            .iter()
            .filter(|b| **b != apart)
            .map(ToString::to_string)
            .collect();
        // None left (mitcad#1603): the tool joins nothing and stays a body
        // of its own; MitCad's empty list would join every body, the one
        // kept apart too.
        if joined.is_empty() {
            let (new_body, none) = im.operation(Operation::NewBody, &[], component)?;
            operation = new_body;
            participants = none;
        } else {
            participants = json!(joined);
        }
    }
    let mut def = json!({"type": "extrude", "extent": extent, "flip": flip,
        "operation": operation, "participants": participants});
    match thin {
        Some(thin) => def["thin"] = thin,
        None => def["profiles"] = json!(profiles),
    }
    if x.start_offset.is_some() {
        def["start"] = json!({"type": "offset", "offset": im.slot(f, "/extent/start_offset")?});
    }
    if let Some(from) = x.from {
        let index = usize::from(names_a_face(f, "/extent/to"));
        let object = match im.object_ref(f, "/extent/from_ref", component)? {
            Some(object) => object,
            None => im.object_at(
                component,
                from,
                normal,
                f.face_names.get(index).map(String::as_str),
            ),
        };
        let offset = match x.start_offset {
            Some(_) => json!(im.slot(f, "/extent/start_offset")?),
            None => json!(im.params.unnamed(im.doc, "0")),
        };
        def["start"] = json!({"type": "object", "object": object, "offset": offset});
    }
    Ok(def)
}

/// A thin extrude's wall (mitcad#463) as Mitcad's `thin` along the curves.
/// The file's inside of a wall (the area a closed chain encloses, the side
/// an open one bends toward) is side 2 of Mitcad's, which orders the
/// chains the same way; its outside is side 1.
fn thin_wall<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    t: &k::ThinWall,
    sketch: &super::sketch::SketchMade,
) -> Result<Value, String> {
    if t.curves.is_empty() {
        return Err("the thin extrude has no curves".to_owned());
    }
    let curves = t
        .curves
        .iter()
        .map(|c| sketch.curve(c))
        .collect::<Result<Vec<_>, _>>()?;
    let mut wall = match t.side {
        k::ThinSide::Center => {
            json!({"location": "center", "thickness": im.slot(f, "/thin/thickness")?})
        }
        k::ThinSide::Inside => {
            json!({"location": "side2", "thickness": im.slot(f, "/thin/thickness")?})
        }
        k::ThinSide::Outside => {
            json!({"location": "side1", "thickness": im.slot(f, "/thin/thickness")?})
        }
        // `thickness` inside, `thickness2` outside.
        k::ThinSide::TwoSides => json!({"location": "both",
            "thickness": im.slot(f, "/thin/thickness2")?,
            "thickness2": im.slot(f, "/thin/thickness")?}),
    };
    wall["curves"] = json!({"sketch": sketch.uid.to_string(), "curves": curves});
    Ok(wall)
}

/// The axis of a revolve in the sketch: a reference and its direction in
/// component coordinates (from a point on it).
fn revolve_axis<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    sketch: u64,
    axis: &k::AxisRef,
    component: ComponentUid,
) -> Result<(Value, [f64; 3], [f64; 3]), String> {
    // A construction axis (format 31) or an edge or round face of the
    // model (format 39), where MitCad finds it.
    let model = match axis {
        k::AxisRef::Construction { feature } => Some(k::GeoRef::Axis { feature: *feature }),
        k::AxisRef::Model { geo } => Some(geo.clone()),
        _ => None,
    };
    if let Some(g) = model {
        let mut notes = Vec::new();
        let reference = im.geo(&g, component, &mut notes)?;
        let r: mitcad_model::GeomRef =
            serde_json::from_value(reference.clone()).map_err(|e| e.to_string())?;
        let line = im.doc.resolve_axis(&r)?;
        return Ok((reference, line.origin, line.direction));
    }
    // A line through a point: its origin's expressions (format 51) move it
    // (mitcad#7141).
    if let k::AxisRef::Line { origin, dir } = axis {
        let o = im.position(origin)?;
        return Ok((im.axis_reference(&o, *dir, component)?, o.now, *dir));
    }
    // A line of another sketch than the profile's (format 52).
    let sketch = match axis {
        k::AxisRef::SketchLine {
            sketch: Some(other),
            ..
        } => *other,
        _ => sketch,
    };
    let s = im
        .sketches
        .get(&sketch)
        .ok_or("the axis's sketch did not come in")?;
    let frame = s.frame;
    Ok(match axis {
        k::AxisRef::SketchLine { curve, .. } => {
            let i = s
                .sketch
                .curve_index(curve)
                .ok_or_else(|| format!("no line {curve}"))?;
            let mitcad_sketch::CurveKind::Line { a, b } = s.sketch.curves[i].kind else {
                return Err(format!("{curve} is not a line"));
            };
            let (pa, pb) = (s.sketch.points[a].pos, s.sketch.points[b].pos);
            let o = frame.point(pa);
            let d = frame.direction([pb[0] - pa[0], pb[1] - pa[1]]);
            (
                json!({"sketch": s.uid.to_string(), "curve": s.curve(curve)?}),
                o,
                d,
            )
        }
        k::AxisRef::SketchAxis { axis } => {
            let d = if axis.eq_ignore_ascii_case("y") {
                frame.y
            } else {
                frame.x
            };
            (json!({"origin": frame.o, "direction": d}), frame.o, d)
        }
        k::AxisRef::World { axis } => {
            let d = match axis.to_ascii_uppercase().as_str() {
                "X" => [1.0, 0.0, 0.0],
                "Y" => [0.0, 1.0, 0.0],
                _ => [0.0, 0.0, 1.0],
            };
            (json!(axis.to_ascii_lowercase()), [0.0; 3], d)
        }
        k::AxisRef::Line { .. } | k::AxisRef::Construction { .. } | k::AxisRef::Model { .. } => {
            unreachable!("taken above")
        }
    })
}

use mitcad_solidcraft::sketch as mitcad_sketch;

fn revolve<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let r: k::Revolve = f.typed()?;
    let def = revolve_def(im, f, component, &r, None)?;
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::parametric())
}

/// The definition of a revolve; `profiles` instead of the file's selection
/// (a surface revolve's, mitcad#455).
pub(super) fn revolve_def<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
    r: &k::Revolve,
    profiles: Option<Vec<Value>>,
) -> Result<Value, NotMapped> {
    let profiles = match profiles {
        Some(profiles) => profiles,
        None => im.profiles(r.sketch, &r.profiles)?,
    };
    let (axis, origin, dir) = revolve_axis(im, r.sketch, &r.axis, component)?;
    let s = im
        .sketches
        .get(&r.sketch)
        .cloned()
        .ok_or("the sketch did not come in")?;
    // The way round: SolidCraft's newer revolves turn their profiles
    // towards the sketch normal (`canonical_revolve_axis`); older ones by
    // the axis' own sign, as Mitcad does.
    let mut sign = 1.0;
    if r.convention == k::RevolveConvention::SketchNormal {
        let centre = profile_centre(&s.sketch, &s.frame);
        let v = mitcad_import_base::geom::sub(centre, origin);
        if dot(cross(dir, v), s.frame.normal()) < 0.0 {
            sign = -1.0;
        }
    }
    let angle = r.angle.as_str();
    let full = mitcad_solidcraft::expr::literal(angle, std::f64::consts::PI / 180.0)
        .is_some_and(|a| (a.abs() - std::f64::consts::TAU).abs() < 1e-9);
    let extent = if later::has(f, "/to_ref") {
        json!({"type": "to_object", "object": revolve_object(im, f, r, component)?})
    } else if let Some(to) = r.to {
        json!({"type": "to_object", "object": im.object_at(component, to, s.frame.normal(), f.face_names.first().map(String::as_str))})
    } else if full && r.angle2.is_none() {
        json!({"type": "full"})
    } else if r.symmetric {
        json!({"type": "symmetric", "angle": im.slot_of(f, "/angle", |n| format!("{n} / 2"))?})
    } else if r.angle2.is_some() {
        let (a1, a2) = (im.slot(f, "/angle")?, im.slot(f, "/angle2")?);
        if sign < 0.0 {
            json!({"type": "two_sides", "angle1": a2, "angle2": a1})
        } else {
            json!({"type": "two_sides", "angle1": a1, "angle2": a2})
        }
    } else if sign < 0.0 {
        json!({"type": "angle", "angle": im.slot_of(f, "/angle", |n| format!("-{n}"))?})
    } else {
        json!({"type": "angle", "angle": im.slot(f, "/angle")?})
    };
    let (operation, participants) = im.operation(r.operation, &r.targets, component)?;
    Ok(
        json!({"type": "revolve", "profiles": profiles, "axis": axis, "extent": extent,
        "operation": operation, "participants": participants}),
    )
}

/// The object a revolve runs to given as a reference (format 87): a plane
/// through the axis, or a point, which stands for the plane through the axis
/// and the point (a hidden construction plane: MitCad's revolve takes no
/// point).
fn revolve_object<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    r: &k::Revolve,
    component: ComponentUid,
) -> Result<Value, NotMapped> {
    let value = f.def.get("to_ref").cloned().unwrap_or(Value::Null);
    let geo: k::GeoRef =
        serde_json::from_value(value).map_err(|e| format!("the object it runs to: {e}"))?;
    if later::is_plane(&geo) {
        let object = im.object_ref(f, "/to_ref", component)?;
        return Ok(object.ok_or("the object it runs to is missing")?);
    }
    let axis = match &r.axis {
        k::AxisRef::SketchLine { curve, sketch } => k::GeoRef::SketchCurve {
            sketch: sketch.unwrap_or(r.sketch),
            curve: curve.clone(),
        },
        k::AxisRef::World { axis } => k::GeoRef::World { axis: axis.clone() },
        k::AxisRef::Model { geo } => geo.clone(),
        k::AxisRef::Construction { feature } => k::GeoRef::Axis { feature: *feature },
        k::AxisRef::SketchAxis { .. } | k::AxisRef::Line { .. } => {
            return Err(NotMapped::Unmapped(
                "it turns to a point about an axis no geometry of the design holds, so no plane through both can be made"
                    .to_owned(),
            ));
        }
    };
    let plane = later::plane_through(axis, geo);
    let made = im.plane_ref(&plane, &mut std::iter::empty(), component, None)?;
    if let Some(uid) = made
        .geom
        .as_str()
        .and_then(|g| g.parse::<FeatureUid>().ok())
    {
        let _ = im.doc.set_feature_visible(uid, false);
        im.helpers.insert(uid);
    }
    Ok(json!({"type": "plane", "plane": made.geom}))
}

/// The centre of a sketch's non-construction points, in component
/// coordinates (which side of an axis its profiles lie on).
fn profile_centre(s: &mitcad_sketch::Sketch, frame: &Frame) -> [f64; 3] {
    let pts: Vec<[f64; 2]> = s
        .curves
        .iter()
        .filter(|c| !c.is_construction())
        .flat_map(|c| match &c.kind {
            mitcad_sketch::CurveKind::Line { a, b } => vec![*a, *b],
            mitcad_sketch::CurveKind::Circle { c, .. }
            | mitcad_sketch::CurveKind::Ellipse { c, .. } => vec![*c],
            mitcad_sketch::CurveKind::Arc { a, b, .. } => vec![*a, *b],
            mitcad_sketch::CurveKind::Spline { pts, .. } => pts.clone(),
            mitcad_sketch::CurveKind::Conic { a, b, .. } => vec![*a, *b],
        })
        .filter_map(|i| s.points.get(i).map(|p| p.pos))
        .collect();
    let n = pts.len().max(1) as f64;
    let c = pts
        .iter()
        .fold([0.0, 0.0], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n]);
    frame.point(c)
}

/// Edges by their picks, grouped by body (in pick order).
fn edges_by_body<K: Kernel>(
    im: &Importer<'_, '_, K>,
    component: ComponentUid,
    body: Option<&str>,
    picks: &[[f64; 3]],
    names: &[String],
) -> Result<BTreeMap<String, (BodyUid, Vec<String>)>, String> {
    let mut out: BTreeMap<String, (BodyUid, Vec<String>)> = BTreeMap::new();
    for (k, p) in picks.iter().enumerate() {
        let (b, e) = im.edge_named(component, body, *p, names.get(k).map(String::as_str))?;
        let entry = out.entry(b.to_string()).or_insert((b, Vec::new()));
        if !entry.1.contains(&e) {
            entry.1.push(e);
        }
    }
    Ok(out)
}

fn fillet<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let fl: k::Fillet = f.typed()?;
    let mut notes = Vec::new();
    // Rounds that turn round a sharp side edge swept round it (format 51):
    // MitCad's meet as its fillet makes them.
    // `auto` (format 68) sweeps them where that builds and mitres them
    // elsewhere.
    match fl.turn.as_deref() {
        None | Some("mitre") => {}
        Some("auto") => notes.push(
            "two rounds meeting at a sharp side edge meet as MitCad's fillet makes them (the file sweeps them round the edge where that builds)"
                .to_owned(),
        ),
        Some(_) => notes.push(
            "two rounds meeting at a sharp side edge meet as MitCad's fillet makes them (the file sweeps them round the edge)"
                .to_owned(),
        ),
    }
    // Each picked edge at its own radius (format 60): one set per edge,
    // each body's sets one fillet.
    if !fl.edge_radii.is_empty() {
        return edge_radii_fillet(im, f, component, &fl, notes);
    }
    if matches!(fl.style, k::FilletStyle::FullRound) {
        return full_round(im, f, component, &fl);
    }
    let mut groups = edges_by_body(im, component, fl.body.as_deref(), &fl.edges, &f.edge_names)?;
    // Whole faces picked (format 78): every edge round them, on every
    // recompute.
    let faces = faces_by_body(im, f, component, fl.body.as_deref())?;
    for (key, (b, _)) in &faces {
        groups.entry(key.clone()).or_insert((*b, Vec::new()));
    }
    // Corners set back by distances of their own, by the body the corner is
    // on.
    let mut setbacks: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (i, corner) in fl.setbacks.iter().enumerate() {
        let (key, vertex) = groups
            .iter()
            .find_map(|(key, (b, _))| Some((key.clone(), im.vertex_of(*b, corner.vertex)?)))
            .ok_or("a corner it sets back is not on the bodies it rounds")?;
        let distance = im.slot(f, &format!("/setbacks/{i}/distance"))?;
        setbacks
            .entry(key)
            .or_default()
            .push(json!({"vertex": vertex, "distance": distance}));
    }
    // (A variable radius is part of its law's control radii.)
    let radius = match fl.style {
        k::FilletStyle::Variable { .. } => String::new(),
        _ => im.slot(f, "/radius")?,
    };
    let size = match &fl.style {
        // Taken above.
        k::FilletStyle::FullRound => json!({"type": "full_round"}),
        k::FilletStyle::TwoDistance { distance2, .. } => {
            // Which face takes which distance is the geometry kernel's
            // choice in SolidCraft, and the file does not say it.
            if distance2 != &fl.radius {
                return Err(NotMapped::Unmapped(
                    "a round of two different distances: the file does not say which of the two faces takes which"
                        .to_owned(),
                ));
            }
            json!({"type": "asymmetric", "distance1": radius,
                "distance2": im.slot(f, "/style/distance2")?})
        }
        k::FilletStyle::Constant | k::FilletStyle::Curvature => {
            json!({"type": "constant", "radius": radius})
        }
        k::FilletStyle::Chord => json!({"type": "chord_length", "length": radius}),
        // The radius along each edge from its end nearest `start`: straight
        // between the radii given, or a cubic through them.
        k::FilletStyle::Variable {
            start, mid, smooth, ..
        } => {
            varies_on_edges(&faces)?;
            let (knots, controls) = variable_law(im, f, mid, *smooth)?;
            spline_fillet(
                im, f, component, &fl, &groups, *start, &knots, &controls, &mut notes,
            )?;
            if let Some(fit) = fl.fit.as_deref().filter(|fit| *fit != "exact") {
                notes.push(format!(
                    "the radius is exact (the file reduces or tapers it where it does not fit: `{fit}`)"
                ));
            }
            return Ok(Mapped::partial(notes));
        }
        k::FilletStyle::Spline {
            start,
            knots,
            radii,
        } => {
            varies_on_edges(&faces)?;
            let mut controls = vec![radius];
            for i in 0..radii.len() {
                controls.push(im.slot(f, &format!("/style/radii/{i}"))?);
            }
            spline_fillet(
                im, f, component, &fl, &groups, *start, knots, &controls, &mut notes,
            )?;
            if let Some(fit) = fl.fit.as_deref().filter(|fit| *fit != "exact") {
                notes.push(format!(
                    "the radius is exact (the file reduces or tapers it where it does not fit: `{fit}`)"
                ));
            }
            return Ok(Mapped::partial(notes));
        }
    };
    if fl.fit.as_deref().is_some_and(|f| f != "exact") {
        notes.push(format!(
            "the radius is exact (the file reduces or tapers it where it does not fit: `{}`)",
            fl.fit.as_deref().unwrap_or_default()
        ));
    }
    let curvature = matches!(fl.style, k::FilletStyle::Curvature);
    let corners = fl.corner.as_deref() == Some("g2");
    if corners {
        notes.push(
            "corners where three roundings meet are setback patches (G2 corners in the file)"
                .to_owned(),
        );
    }
    let several = groups.len() > 1;
    for (i, (key, (b, edges))) in groups.iter().enumerate() {
        // Only the picked edges (format 49), else their tangent chains.
        let mut set =
            json!({"edges": edges, "size": size.clone(), "tangent_chain": fl.tangent_chain});
        if let Some((_, faces)) = faces.get(key) {
            set["faces"] = json!(faces);
        }
        if curvature {
            set["continuity"] = json!("curvature");
        }
        let mut def = json!({"type": "fillet", "body": b.to_string(), "sets": [set]});
        if corners {
            def["rolling_ball_corners"] = json!(false);
        }
        if let Some(corners) = setbacks.get(key) {
            def["rolling_ball_corners"] = json!(false);
            def["setbacks"] = json!(corners);
        }
        let name = if several {
            format!("{} ({})", f.name, i + 1)
        } else {
            f.name.clone()
        };
        im.add(&def, Some(&name), component)?;
    }
    Ok(Mapped::partial(notes))
}

/// The whole faces a fillet or a chamfer picks (`faces`), by body.
fn faces_by_body<K: Kernel>(
    im: &Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
    body: Option<&str>,
) -> Result<BTreeMap<String, (BodyUid, Vec<String>)>, String> {
    let mut out: BTreeMap<String, (BodyUid, Vec<String>)> = BTreeMap::new();
    for (i, p) in later::points(f, "/faces").into_iter().enumerate() {
        let (b, face) =
            im.face_named(component, body, p, f.face_names.get(i).map(String::as_str))?;
        let entry = out.entry(b.to_string()).or_insert((b, Vec::new()));
        if !entry.1.contains(&face) {
            entry.1.push(face);
        }
    }
    Ok(out)
}

/// A full round (format 100): the file picks a side, the end to round and
/// the opposite side; MitCad's full round takes the two edges of the end,
/// where it meets the sides.
fn full_round<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
    fl: &k::Fillet,
) -> MapResult {
    let picks = later::points(f, "/faces");
    let mut faces = Vec::new();
    for (i, p) in picks.iter().enumerate() {
        let name = f.face_names.get(i).map(String::as_str);
        faces.push(im.face_named(component, fl.body.as_deref(), *p, name)?);
    }
    let [(b, side1), (_, end), (_, side2)] = faces.as_slice() else {
        return Err(NotMapped::Failed(
            "a full round needs a side, the end to round and the opposite side".to_owned(),
        ));
    };
    if faces.iter().any(|(other, _)| other != b) {
        return Err(NotMapped::Failed(
            "the three faces of its full round are on different bodies".to_owned(),
        ));
    }
    let shape = im
        .doc
        .body_shape(*b)
        .ok_or("the body it rounds has no shape")?;
    let mut edges: Vec<String> = Vec::new();
    for side in [side1, side2] {
        let between = |name: &mitcad_model::EdgeName| {
            let on = |face: &String| name.faces().iter().any(|n| n.to_string() == *face);
            on(end) && on(side)
        };
        let found = im
            .doc
            .kernel()
            .edges(shape)
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|e| e.name)
            .find(|name| {
                name.parse::<mitcad_model::EdgeName>()
                    .is_ok_and(|n| between(&n))
            })
            .ok_or("the end it rounds does not meet both sides in an edge")?;
        edges.push(found);
    }
    let def = json!({"type": "fillet", "body": b.to_string(),
        "sets": [{"edges": edges, "size": {"type": "full_round"}}]});
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::parametric())
}

/// A fillet that rounds each picked edge at its own radius (`edge_radii`,
/// format 60: a constant, exact, rolling-corner, mitred round of the picked
/// edges alone): one MitCad set per edge with that radius's slot, the sets
/// of a body one fillet.
fn edge_radii_fillet<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
    fl: &k::Fillet,
    notes: Vec<String>,
) -> MapResult {
    if fl.edge_radii.len() != fl.edges.len() {
        return Err(NotMapped::Failed(format!(
            "it gives {} edge radii for {} edges",
            fl.edge_radii.len(),
            fl.edges.len()
        )));
    }
    // SolidCraft refuses edge radii with any other option
    // (`EDGE_RADII_TAKE`); so does the import.
    let plain = matches!(fl.style, k::FilletStyle::Constant)
        && fl.fit.as_deref().is_none_or(|x| x == "exact")
        && fl.corner.as_deref().is_none_or(|x| x == "rolling")
        && fl.setbacks.is_empty()
        && fl.turn.as_deref().is_none_or(|x| x == "mitre")
        && !fl.tangent_chain;
    if !plain {
        return Err(NotMapped::Failed(
            "each edge at its own radius is a constant round of the picked edges alone: it takes a constant radius, an exact fit, rolling corners, no setbacks, mitered turns and no tangent chains (SolidCraft refuses it too)"
                .to_owned(),
        ));
    }
    let mut bodies: BTreeMap<String, (BodyUid, Vec<Value>)> = BTreeMap::new();
    let mut seen: Vec<String> = Vec::new();
    for (k, p) in fl.edges.iter().enumerate() {
        let (b, edge) = im.edge_named(
            component,
            fl.body.as_deref(),
            *p,
            f.edge_names.get(k).map(String::as_str),
        )?;
        // An edge may be in one set only: a second pick of it keeps the
        // first's radius.
        if seen.contains(&edge) {
            continue;
        }
        seen.push(edge.clone());
        let radius = im.slot(f, &format!("/edge_radii/{k}"))?;
        let set = json!({"edges": [edge], "size": {"type": "constant", "radius": radius},
            "tangent_chain": false});
        bodies
            .entry(b.to_string())
            .or_insert((b, Vec::new()))
            .1
            .push(set);
    }
    let several = bodies.len() > 1;
    for (i, (b, sets)) in bodies.values().enumerate() {
        let def = json!({"type": "fillet", "body": b.to_string(), "sets": sets});
        let name = if several {
            format!("{} ({})", f.name, i + 1)
        } else {
            f.name.clone()
        };
        im.add(&def, Some(&name), component)?;
    }
    Ok(Mapped::partial(notes))
}

/// A radius that varies runs along picked edges, not round picked faces.
fn varies_on_edges(faces: &BTreeMap<String, (BodyUid, Vec<String>)>) -> Result<(), NotMapped> {
    if faces.is_empty() {
        Ok(())
    } else {
        Err(NotMapped::Unmapped(
            "a varying radius round whole faces: each of their edges would need an end to start from"
                .to_owned(),
        ))
    }
}

/// A variable radius as a B-spline of the position along the edge, its
/// knots and the slots of its control radii: straight between the radii,
/// or, `smooth` through three or more, cubic pieces whose slope at each is
/// that of the line between its neighbours (`RadiusSpline::through`).
fn variable_law<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    mid: &[(f64, k::Expr)],
    smooth: bool,
) -> Result<(Vec<f64>, Vec<String>), String> {
    let mut points = vec![(0.0, im.term(f, "/radius")?)];
    for (i, (at, _)) in mid.iter().enumerate() {
        points.push((*at, im.term(f, &format!("/style/mid/{i}/1"))?));
    }
    points.push((1.0, im.term(f, "/style/radius2")?));
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    points.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9);
    let n = points.len();
    if !smooth || n < 3 {
        let mut knots = vec![0.0];
        knots.extend(points.iter().map(|p| p.0));
        knots.push(1.0);
        let radii = points
            .iter()
            .map(|(_, r)| im.params.unnamed(im.doc, r))
            .collect();
        return Ok((knots, radii));
    }
    // A third of the span from point `i` along its slope.
    let handle = |i: usize, span: f64| {
        let ((t0, r0), (t1, r1)) = (&points[i.saturating_sub(1)], &points[(i + 1).min(n - 1)]);
        format!("{} * ({r1} - {r0})", span / 3.0 / (t1 - t0))
    };
    let mut knots = vec![0.0; 4];
    let mut radii = vec![points[0].1.clone()];
    for i in 0..n - 1 {
        let ((t0, r0), (t1, r1)) = (&points[i], &points[i + 1]);
        let span = t1 - t0;
        radii.push(format!("{r0} + {}", handle(i, span)));
        radii.push(format!("{r1} - {}", handle(i + 1, span)));
        radii.push(r1.clone());
        knots.extend(if i + 2 == n {
            vec![1.0; 4]
        } else {
            vec![*t1; 3]
        });
    }
    let radii = radii.iter().map(|r| im.params.unnamed(im.doc, r)).collect();
    Ok((knots, radii))
}

/// A fillet whose radius along each edge is a B-spline of the position
/// (mitcad#464): the file rounds its edges one at a time, each from its end
/// nearest `start`, so each edge is a Mitcad fillet of its own with a
/// spline radius starting at that end. `radii` are the slots of the control
/// radii (the file's `radius` and its `radii`).
#[allow(clippy::too_many_arguments)]
fn spline_fillet<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
    fl: &k::Fillet,
    groups: &BTreeMap<String, (BodyUid, Vec<String>)>,
    start: [f64; 3],
    knots: &[f64],
    radii: &[String],
    notes: &mut Vec<String>,
) -> Result<(), NotMapped> {
    let count: usize = groups.values().map(|(_, edges)| edges.len()).sum();
    let mut k = 0;
    for (b, edges) in groups.values() {
        for edge in edges {
            k += 1;
            // Along the picked edge's whole tangent chain (format 75) the
            // radius starts at the chain's end.
            let vertex = if fl.tangent_chain {
                im.vertex_of(*b, start)
            } else {
                Some(im.edge_end_vertex(*b, edge, start)?)
            };
            let mut size = json!({"type": "spline", "knots": knots, "radii": radii});
            match vertex {
                Some(vertex) => size["start_vertex"] = json!(vertex),
                None => notes.push(
                    "the varying radius starts at the end of the chain MitCad finds first"
                        .to_owned(),
                ),
            }
            let set = json!({"edges": [edge], "size": size, "tangent_chain": fl.tangent_chain});
            let def = json!({"type": "fillet", "body": b.to_string(), "sets": [set]});
            let name = if count > 1 {
                format!("{} ({k})", f.name)
            } else {
                f.name.clone()
            };
            im.add(&def, Some(&name), component)?;
        }
    }
    Ok(())
}

fn chamfer<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let c: k::Chamfer = f.typed()?;
    let notes = Vec::new();
    let groups = edges_by_body(im, component, c.body.as_deref(), &c.edges, &f.edge_names)?;
    let d = im.slot(f, "/distance")?;
    let size = if c.distance2.is_some() {
        json!({"type": "two_distances", "distance1": d, "distance2": im.slot(f, "/distance2")?})
    } else if c.angle.is_some() {
        json!({"type": "distance_angle", "distance": d, "angle": im.slot(f, "/angle")?})
    } else {
        json!({"type": "equal_distance", "distance": d})
    };
    let unequal = c.distance2.is_some() || c.angle.is_some();
    let several = groups.len() > 1;
    for (i, (b, edges)) in groups.values().enumerate() {
        let sets: Vec<Value> = if unequal {
            // The first distance is on the face that faces up most (the
            // other with `flip`): each edge's own reference face.
            edges
                .iter()
                .map(|e| {
                    let reference = up_face(im, *b, e, c.flip);
                    let mut set = json!({"edges": [e], "size": size.clone(),
                        "tangent_chain": c.tangent_chain});
                    if let Some(r) = reference {
                        set["reference_face"] = json!(r);
                    }
                    set
                })
                .collect()
        } else {
            vec![json!({"edges": edges, "size": size.clone(), "tangent_chain": c.tangent_chain})]
        };
        let mut def = json!({"type": "chamfer", "body": b.to_string(), "sets": sets});
        // How three chamfered edges close their corner (format 77).
        match later::text(f, "/corner") {
            Some("mitre") => def["corner"] = json!("miter"),
            Some("chamfer") => def["corner"] = json!("chamfer"),
            _ => {}
        }
        let name = if several {
            format!("{} ({})", f.name, i + 1)
        } else {
            f.name.clone()
        };
        im.add(&def, Some(&name), component)?;
    }
    Ok(Mapped::partial(notes))
}

/// Of an edge's two faces, the one whose normal at the edge points up
/// most (the other with `flip`).
fn up_face<K: Kernel>(
    im: &Importer<'_, '_, K>,
    body: BodyUid,
    edge: &str,
    flip: bool,
) -> Option<String> {
    let name: mitcad_model::EdgeName = edge.parse().ok()?;
    let shape = im.doc.body_shape(body)?;
    let kernel = im.doc.kernel();
    let mid = kernel
        .path_point(
            shape,
            std::slice::from_ref(&name),
            mitcad_model::datum::PathParameter::Fraction(0.5),
        )
        .ok()?
        .point;
    let faces = name.faces();
    let up = |face: &mitcad_model::FaceName| {
        kernel
            .face_point_normal(shape, face, mid)
            .map(|s| s.normal[2])
            .unwrap_or(0.0)
    };
    let (a, b) = (up(&faces[0]), up(&faces[1]));
    let first = if a >= b { 0 } else { 1 };
    let pick = if flip { 1 - first } else { first };
    Some(faces[pick].to_string())
}

/// The three expressions of a point or direction field.
fn triple(f: &Feature, key: &str) -> [k::Expr; 3] {
    std::array::from_fn(|i| {
        k::Expr(
            f.def[key]
                .get(i)
                .and_then(inputs::expr_text)
                .unwrap_or_else(|| "0".to_owned()),
        )
    })
}

/// Where a primitive stands: on `plane` at the coordinates given, or
/// placed by picked or construction geometry (`at`).
enum Stand {
    Plane(Value, [Value; 2]),
    At(Value),
}

/// A primitive on the plane across its axis through its base point. The
/// position follows its expressions (mitcad#7141): along an origin plane's
/// axes as the primitive's own coordinates and the height of the plane it
/// stands on; across any other axis as a construction point it is placed
/// at.
fn primitive<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let mut centred = false;
    let mut turn = None;
    let mut references = Vec::new();
    let z = || ["0", "0", "1"].map(|e| k::Expr(e.to_owned()));
    let (corner_key, axis, op) = match f.kind.as_str() {
        "box" => {
            let b: k::BoxPrimitive = f.typed()?;
            centred = b.centred;
            // Turned about its point (format 77).
            turn = b.turn;
            ("corner", z(), b.operation)
        }
        "cylinder" => {
            let c: k::Cylinder = f.typed()?;
            // Format 41: placed by distances from edges of its face.
            references = c.references;
            ("base", c.axis, c.operation)
        }
        // A cone or a frustum (format 40, mitcad#2239): placed as a
        // cylinder, its base on the plane.
        "cone" => {
            let c: k::Cone = f.typed()?;
            references = c.references;
            ("base", c.axis, c.operation)
        }
        "sphere" => {
            let s: k::Sphere = f.typed()?;
            ("center", z(), s.operation)
        }
        _ => {
            let t: k::Torus = f.typed()?;
            ("center", z(), t.operation)
        }
    };
    let mut p = im.position(&triple(f, corner_key))?;
    let axis = im.direction(&axis)?;
    // The box's own axes: the component's, or turned.
    let (x_axis, y_axis, up) = match &turn {
        Some(m) => {
            let column = |i: usize| unit([m[i][0], m[i][1], m[i][2]]);
            (
                column(0).ok_or("the box's turn is no rotation")?,
                column(1).ok_or("the box's turn is no rotation")?,
                column(2).ok_or("the box's turn is no rotation")?,
            )
        }
        None => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], axis.now),
    };
    // A box placed by its center (format 54): its corner half its size
    // from it, so that a new length or width grows it both ways; its height
    // both ways of the plane.
    if centred {
        for (pointer, along) in [("/length", x_axis), ("/width", y_axis)] {
            let half = im.input_linear(f, pointer)?.times(-0.5);
            let (_, expr) = im.input(f, pointer);
            let now = im.eval(&expr.unwrap_or_default(), Kind::Length)? / 2.0;
            p = p.moved(along, &half, -now);
        }
    }
    let stand = if !references.is_empty() {
        let down = up.map(|v| -v);
        let at = im.at_edges(f, &references, &p, down, component)?;
        // It stands on the face it is measured on, square to it.
        let normal = im.mitcad_frame(&at_plane(&at))?.normal();
        if !super::positions::same_direction(normal, up) {
            return Err(NotMapped::Unmapped(
                "it is placed by distances from edges of a face it does not stand square on"
                    .to_owned(),
            ));
        }
        Stand::At(at)
    } else if let Some(components) = &axis.follows {
        let (point, plane) = im.plane_square_to(&p, components, component)?;
        Stand::At(json!({"point": point, "plane": plane}))
    } else {
        stand_on(im, &p, up, x_axis, turn.is_some(), component)?
    };
    // The bodies its join, cut or intersection changes: the file's
    // explicit participants (mitcad#2875), as SolidCraft takes them for a
    // primitive, which has no targets of its own. None, or `*`, is every
    // body, as before.
    let participants: &[String] = if op == Operation::NewBody {
        &[]
    } else {
        &f.participants
    };
    let (operation, participants) = im.operation(op, participants, component)?;
    let mut def = match f.kind.as_str() {
        "box" => json!({"type": "box",
            "length": im.slot(f, "/length")?, "width": im.slot(f, "/width")?,
            "height": im.slot(f, "/height")?, "symmetric": centred, "operation": operation}),
        "cylinder" => json!({"type": "cylinder",
            "diameter": im.slot_of(f, "/radius", |n| format!("2 * {n}"))?,
            "height": im.slot(f, "/height")?, "operation": operation}),
        "sphere" => json!({"type": "sphere",
            "diameter": im.slot_of(f, "/radius", |n| format!("2 * {n}"))?, "operation": operation}),
        "cone" => json!({"type": "cone",
            "radius": im.slot(f, "/radius")?, "top_radius": im.slot(f, "/top_radius")?,
            "height": im.slot(f, "/height")?, "operation": operation}),
        _ => json!({"type": "torus",
            "diameter": im.slot_of(f, "/major", |n| format!("2 * {n}"))?,
            "section_diameter": im.slot_of(f, "/minor", |n| format!("2 * {n}"))?,
            "position": "on_center", "operation": operation}),
    };
    match stand {
        Stand::At(at) => def["at"] = at,
        Stand::Plane(plane, uv) => {
            def["plane"] = plane;
            def[if f.kind == "box" { "corner" } else { "center" }] = json!(uv);
        }
    }
    if participants.as_array().is_some_and(|p| !p.is_empty()) {
        def["participants"] = participants;
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::parametric())
}

/// The plane or face whose normal an `at` placement runs along.
fn at_plane(at: &Value) -> Value {
    at.get("face")
        .or_else(|| at.get("plane"))
        .cloned()
        .unwrap_or(Value::Null)
}

/// Where a primitive with its base at `p` and its axis along `up` stands:
/// on an origin plane when the axis is one of the model's, moved along its
/// normal; across any other axis (or `turned` from the model's) on a plane
/// of its own through the point.
fn stand_on<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    p: &super::positions::Position,
    up: [f64; 3],
    x_axis: [f64; 3],
    turned: bool,
    component: ComponentUid,
) -> Result<Stand, NotMapped> {
    let origin_plane = if turned {
        None
    } else if (up[2] - 1.0).abs() < 1e-12 {
        Some(("xy", Frame::XY))
    } else if (up[1] - 1.0).abs() < 1e-12 {
        Some((
            "xz",
            Frame {
                o: [0.0; 3],
                x: [1.0, 0.0, 0.0],
                y: [0.0, 0.0, -1.0],
            },
        ))
    } else if (up[0] - 1.0).abs() < 1e-12 {
        Some((
            "yz",
            Frame {
                o: [0.0; 3],
                x: [0.0, 0.0, -1.0],
                y: [0.0, 1.0, 0.0],
            },
        ))
    } else {
        None
    };
    if let Some((name, frame)) = origin_plane {
        let height = p.along(frame.normal());
        let plane = if height.is_number() && dot(p.now, frame.normal()).abs() < 1e-12 {
            json!(name)
        } else {
            let distance = im.coordinate(&height);
            let def = json!({"type": "construction_plane",
                "definition": {"type": "offset", "plane": name, "distance": distance}});
            json!(im.add_helper(&def, component)?.to_string())
        };
        // After the helper: the slots of the primitive itself.
        let u = im.coordinate(&p.along(frame.x));
        let v = im.coordinate(&p.along(frame.y));
        return Ok(Stand::Plane(plane, [u, v]));
    }
    let x = if turned {
        x_axis
    } else {
        unit(cross([0.0, 0.0, 1.0], up)).unwrap_or([1.0, 0.0, 0.0])
    };
    if p.is_fixed() {
        let def = json!({"type": "construction_plane",
            "definition": {"type": "fixed", "origin": p.now, "x_axis": x, "y_axis": cross(up, x)}});
        let uid = im.add_helper(&def, component)?;
        return Ok(Stand::Plane(
            json!(uid.to_string()),
            [json!(0.0), json!(0.0)],
        ));
    }
    let point = im.point_reference(p, component)?;
    Ok(Stand::At(json!({"point": point,
        "plane": {"origin": [0.0, 0.0, 0.0], "normal": up, "x_axis": x}})))
}

fn combine<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let c: k::Combine = f.typed()?;
    if c.operation == Operation::NewBody {
        return Err(NotMapped::Failed(
            "a combine needs join, cut or intersect".to_owned(),
        ));
    }
    let target = im.body(&c.target)?;
    let tools = im.body_ids(&c.tools)?;
    let mut def = json!({"type": "combine", "target": target.to_string(), "tools": tools,
        "operation": c.operation.as_str(), "keep_tools": c.keep_tools});
    // A cut round a grown tool (format 69): MitCad's clearance, which moves
    // the tool's faces out until they meet.
    if later::has(f, "/offset") {
        if later::text(f, "/offset_edges") == Some("round") {
            return Err(NotMapped::Unmapped(
                "a clearance round the tool with its edges rounded, where MitCad's clearance keeps them sharp"
                    .to_owned(),
            ));
        }
        def["clearance"] = json!(im.slot(f, "/offset")?);
    }
    // A join stays one body, as before (mitcad#2986).
    if c.operation.as_str() == "join" {
        def["one_body"] = json!(true);
    }
    // Tools of other components than the one the combine is built in (its
    // target's, mitcad#5520) are linked where their occurrences show them:
    // SolidCraft moves a tool into its target's frame where the design
    // shows both (`tool_frame` in its `crates/doc/src/eval.rs`), as
    // MitCad's `tool_links` read a tool through the placements.
    let host = im.host.get().unwrap_or(component);
    let mut links = serde_json::Map::new();
    for name in c.tools.iter().filter(|n| n.as_str() != "*") {
        let body = im.body(name)?;
        let Some(owner) = im.doc.body_component(body) else {
            continue;
        };
        if owner != host
            && let Some(link) = im.occurrence_link(owner, host)
        {
            links.insert(body.to_string(), link);
        }
    }
    let linked = !links.is_empty();
    if linked {
        def["tool_links"] = Value::Object(links);
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(if linked {
        vec![
            "a tool of it is a body of another component, linked there so it is taken where that component stands"
                .to_owned(),
        ]
    } else {
        Vec::new()
    }))
}

fn construction_plane<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let c: k::ConstructionPlane = f.typed()?;
    let names = im.input_names(f, "/plane");
    let mut it = names.iter().map(String::as_str);
    let made = im.plane_ref(&c.plane, &mut it, component, Some(&f.name))?;
    // A plane that is a reference already (a face's plane taken as it is)
    // is made a construction plane by plane_ref; its frame is kept.
    if let Some(w) = made.world {
        im.planes.insert(f.id, w);
    }
    Ok(Mapped::partial(made.notes))
}

fn construction_axis<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let c: k::ConstructionAxis = f.typed()?;
    let mut notes = Vec::new();
    let definition = match &c.def {
        k::AxisDef::ThroughFace { face } => {
            json!({"type": "circular_face", "face": im.geo(face, component, &mut notes)?})
        }
        k::AxisDef::NormalToFace { face, point } => json!({"type": "normal_to_face_at_point",
            "face": im.geo(face, component, &mut notes)?, "point": im.geo(point, component, &mut notes)?}),
        k::AxisDef::TwoPlanes { a, b } => json!({"type": "two_planes",
            "plane1": im.geo(a, component, &mut notes)?, "plane2": im.geo(b, component, &mut notes)?}),
        k::AxisDef::TwoPoints { a, b } => json!({"type": "two_points",
            "point1": im.geo(a, component, &mut notes)?, "point2": im.geo(b, component, &mut notes)?}),
        k::AxisDef::Edge { edge } => {
            json!({"type": "edge", "edge": im.geo(edge, component, &mut notes)?})
        }
    };
    im.add(
        &json!({"type": "construction_axis", "definition": definition}),
        Some(&f.name),
        component,
    )?;
    Ok(Mapped::partial(notes))
}

fn construction_point<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let c: k::ConstructionPoint = f.typed()?;
    let mut notes = Vec::new();
    let definition = match &c.def {
        k::PointDef::At { point } => {
            json!({"type": "point", "point": im.geo(point, component, &mut notes)?})
        }
        k::PointDef::TwoEdges { a, b } => json!({"type": "two_edges",
            "line1": im.geo(a, component, &mut notes)?, "line2": im.geo(b, component, &mut notes)?}),
        k::PointDef::ThreePlanes { a, b, c } => json!({"type": "three_planes",
            "plane1": im.geo(a, component, &mut notes)?, "plane2": im.geo(b, component, &mut notes)?,
            "plane3": im.geo(c, component, &mut notes)?}),
        k::PointDef::Center { of } => {
            json!({"type": "center", "entity": im.geo(of, component, &mut notes)?})
        }
        k::PointDef::EdgeAndPlane {
            other_side: true, ..
        } => {
            return Err(NotMapped::Unmapped(
                "it is the second of the two points where a round edge crosses its plane, where MitCad's point takes the first"
                    .to_owned(),
            ));
        }
        k::PointDef::EdgeAndPlane { edge, plane, .. } => json!({"type": "edge_and_plane",
            "line": im.geo(edge, component, &mut notes)?, "plane": im.geo(plane, component, &mut notes)?}),
        // With Tangent chain (format 80): along the chain's edges or curves.
        k::PointDef::AlongPath { path, chain, .. } => {
            let path = if *chain {
                im.chain_path_of(path, component, &mut notes)?
            } else {
                im.path_of(path, component, &mut notes)?
            };
            json!({"type": "along_path", "path": path, "distance": im.slot(f, "/def/t")?, "physical": false})
        }
        // At the average of points (format 67): MitCad's own (mitcad#3969).
        k::PointDef::Average { points } => {
            let points = points
                .iter()
                .map(|p| im.geo(p, component, &mut notes))
                .collect::<Result<Vec<_>, _>>()?;
            json!({"type": "average", "points": points})
        }
    };
    im.add(
        &json!({"type": "construction_point", "definition": definition}),
        Some(&f.name),
        component,
    )?;
    Ok(Mapped::partial(notes))
}

/// Faces by their picks, all on one body.
pub(super) fn faces_on_one_body<K: Kernel>(
    im: &Importer<'_, '_, K>,
    component: ComponentUid,
    body: Option<&str>,
    picks: &[[f64; 3]],
    names: &[String],
) -> Result<(Option<BodyUid>, Vec<String>), String> {
    let mut b = body.map(|n| im.body(n)).transpose()?;
    let mut faces = Vec::new();
    for (k, p) in picks.iter().enumerate() {
        let (on, face) = im.face_named(component, body, *p, names.get(k).map(String::as_str))?;
        if b.is_some_and(|b| b != on) {
            return Err("the faces are on several bodies".to_owned());
        }
        b = Some(on);
        if !faces.contains(&face) {
            faces.push(face);
        }
    }
    Ok((b, faces))
}

fn shell<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let s: k::Shell = f.typed()?;
    let (body, faces) =
        faces_on_one_body(im, component, s.body.as_deref(), &s.faces, &f.face_names)?;
    let body = match body {
        Some(b) => b,
        None => *im
            .component_bodies(component)
            .first()
            .ok_or("no body to shell")?,
    };
    let (inside, outside) = match s.direction.as_str() {
        "outside" => (
            json!(im.params.unnamed(im.doc, "0")),
            json!(im.slot(f, "/thickness")?),
        ),
        "both" => {
            let half = im.slot_of(f, "/thickness", |n| format!("{n} / 2"))?;
            let other = im.slot_of(f, "/thickness", |n| format!("{n} / 2"))?;
            (json!(half), json!(other))
        }
        _ => {
            let t = im.slot(f, "/thickness")?;
            (json!(t), json!(im.params.unnamed(im.doc, "0")))
        }
    };
    let def = json!({"type": "shell", "body": body.to_string(), "faces": faces,
        "inside": inside, "outside": outside, "tangent_chain": s.tangent_chain});
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::parametric())
}

fn draft<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let d: k::Draft = f.typed()?;
    let mut notes = Vec::new();
    let (body, faces) =
        faces_on_one_body(im, component, d.body.as_deref(), &d.faces, &f.face_names)?;
    let body = body.ok_or("no faces to draft")?;
    let plane = im.feature_plane(f, &d.neutral, "/neutral", component, &mut notes)?;
    let frame = im.mitcad_frame(&plane)?;
    let flip = dot(frame.normal(), d.pull) < 0.0;
    let def = json!({"type": "draft", "body": body.to_string(), "faces": faces, "plane": plane,
        "angle": im.slot(f, "/angle")?, "flip": flip});
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

/// Move: turned about the axis through the origin (or the move's own point,
/// format 55), then moved (SolidCraft's `kernel::transform`): a rotate and
/// a translate.
fn move_bodies<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let m: k::Move = f.typed()?;
    // Copies placed by their sources' frames in another component (format
    // 57): MitCad copies a body in its own component.
    if m.copy_frames.iter().any(|frame| {
        frame
            .iter()
            .flatten()
            .zip(mitcad_solidcraft::document::IDENTITY.iter().flatten())
            .any(|(a, b)| (a - b).abs() > 1e-9)
    }) {
        return Err(NotMapped::Unmapped(
            "its copies are placed by their sources' placements in another component, which MitCad's move does not take"
                .to_owned(),
        ));
    }
    let mut notes = Vec::new();
    let bodies = im.body_ids(&m.bodies)?;
    let mut moved = bodies.clone();
    let mut copy = m.copy;
    if m.angle.is_some() {
        let axis = m.rotate_axis.unwrap_or([0.0, 0.0, 1.0]);
        // The edge or round face the turn was picked on (format 58): the
        // axis MitCad finds there on every recompute, turned the file's way.
        let about = match &m.rotate_about {
            Some(g) => {
                let reference = im.geo(g, component, &mut notes)?;
                let r: mitcad_model::GeomRef =
                    serde_json::from_value(reference.clone()).map_err(|e| e.to_string())?;
                let line = im.doc.resolve_axis(&r)?;
                Some((reference, dot(line.direction, axis) < 0.0))
            }
            None => None,
        };
        // About the bodies' own middle (format 77): the centre of their box
        // as the earlier steps leave them, and how far from it.
        let middle = later::point(f, "/follows_bodies");
        if middle.is_some() {
            notes.push("it turns about where the middle of its bodies is now".to_owned());
        }
        // About the point its expressions give (format 55, mitcad#7141),
        // else the origin.
        let (axis, angle) = match about {
            Some((reference, false)) => (reference, im.slot(f, "/angle")?),
            Some((reference, true)) => (reference, im.slot_of(f, "/angle", |n| format!("-{n}"))?),
            None => {
                let origin = match (middle, &m.origin) {
                    (Some(off), _) => {
                        let at = im.middle_of(&m.bodies)?;
                        super::positions::Position::fixed(std::array::from_fn(|i| at[i] + off[i]))
                    }
                    (None, Some(o)) => im.position(o)?,
                    (None, None) => super::positions::Position::fixed([0.0; 3]),
                };
                let line = im.axis_reference(&origin, axis, component)?;
                (line, im.slot(f, "/angle")?)
            }
        };
        let def = json!({"type": "move", "bodies": moved, "copy": copy,
            "transform": {"type": "rotate", "axis": axis, "angle": angle}});
        let name = format!("{} (turn)", f.name);
        let before: Vec<BodyUid> = im.doc.bodies().iter().map(|b| b.uid).collect();
        let uid: FeatureUid = im.add(&def, Some(&name), component)?;
        if copy {
            moved = im
                .doc
                .bodies()
                .iter()
                .filter(|b| !before.contains(&b.uid) && b.uid.feature == uid)
                .map(|b| b.uid.to_string())
                .collect();
            copy = false;
        }
    }
    let def = json!({"type": "move", "bodies": moved, "copy": copy,
        "transform": {"type": "translate_xyz", "x": im.slot(f, "/translate/0")?,
            "y": im.slot(f, "/translate/1")?, "z": im.slot(f, "/translate/2")?}});
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

fn scale_bodies<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let s: k::Scale = f.typed()?;
    let bodies = im.body_ids(&s.bodies)?;
    let mut notes = Vec::new();
    // What it scales about (format 75): a pick, found again where MitCad
    // finds it, or the middle of its bodies as they are now.
    let point = match later::text(f, "/about/type") {
        Some("pick") => {
            let at: k::GeoRef = serde_json::from_value(f.def["about"]["at"].clone())
                .map_err(|e| format!("what it scales about does not read: {e}"))?;
            match at {
                k::GeoRef::Face { .. } | k::GeoRef::PlacedEdge { .. } => {
                    notes.push("it scales about the point of its pick as it is now".to_owned());
                    json!({"point": s.origin})
                }
                at => im.geo(&at, component, &mut notes)?,
            }
        }
        Some(_) => {
            notes.push("it scales about where the middle of its bodies is now".to_owned());
            json!({"point": im.middle_of(&s.bodies)?})
        }
        None => json!({"point": s.origin}),
    };
    let scale = if s.factors.is_some() {
        json!({"type": "non_uniform", "x": im.slot(f, "/factors/0")?, "y": im.slot(f, "/factors/1")?,
            "z": im.slot(f, "/factors/2")?})
    } else {
        json!({"type": "uniform", "factor": im.slot(f, "/factor")?})
    };
    let def = json!({"type": "scale", "bodies": bodies, "point": point, "scale": scale});
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

/// Align: `from` onto `to`, with normals the faces meet face to face
/// (SolidCraft's `align_motion`, `crates/doc/src/eval_more.rs`).
fn align<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let bodies: Vec<String> =
        serde_json::from_value(f.def["bodies"].clone()).map_err(|e| e.to_string())?;
    let mut from = later::point(f, "/from").ok_or("it says no point to move from")?;
    let mut to = later::point(f, "/to").ok_or("it says no point to move to")?;
    let mut from_normal = later::point(f, "/from_normal").and_then(unit);
    let mut to_normal = later::point(f, "/to_normal").and_then(unit);
    let flip = later::has(f, "/flip");
    // Frames the bodies move by (format 50).
    if later::has(f, "/from_frame") || later::has(f, "/to_frame") {
        return Err(NotMapped::Unmapped(
            "it brings a frame on the bodies onto another, both found again as the design changes, which the import does not carry over to MitCad's Move"
                .to_owned(),
        ));
    }
    let mut notes = Vec::new();
    let plane_at = |im: &mut Importer<'_, '_, K>,
                    key: &str,
                    notes: &mut Vec<String>|
     -> Result<Option<Value>, NotMapped> {
        let Some(given) = later::set(f, key) else {
            return Ok(None);
        };
        let plane: k::PlaneRef = serde_json::from_value(given.clone())
            .map_err(|e| format!("a plane it aligns by does not read: {e}"))?;
        Ok(Some(im.feature_plane(f, &plane, key, component, notes)?))
    };
    // A plane the bodies move with (format 29): its origin and normal.
    if let Some(plane) = plane_at(im, "/from_plane", &mut notes)? {
        let frame = im.mitcad_frame(&plane)?;
        let n = frame.normal();
        // The saved point, where it is still the plane's.
        let still = dot(sub(from, frame.o), n).abs() < 1e-6;
        if !still {
            from = frame.o;
        }
        from_normal = Some(n);
    }
    // A plane they move onto: the point goes straight along its normal.
    let onto = plane_at(im, "/to_plane", &mut notes)?;
    if let Some(plane) = &onto {
        let frame = im.mitcad_frame(plane)?;
        let n = frame.normal();
        let along = dot(sub(frame.o, from), n);
        to = std::array::from_fn(|i| from[i] + n[i] * along);
        to_normal = Some(n);
    }
    let held = later::has(f, "/from_plane") || onto.is_some();
    if flip
        && held
        && from_normal.is_some() != to_normal.is_some()
        && !later::has(f, "/flip_moves_only")
    {
        return Err(NotMapped::Unmapped(
            "it turns the bodies half round to face along a plane, about a line the file does not give"
                .to_owned(),
        ));
    }
    // A move along some directions only (format 46): what is left of the
    // way from the one point to the other.
    if let Some(axes) = later::set(f, "/axes") {
        let directions: Vec<[f64; 3]> = serde_json::from_value(axes.clone()).map_err(|_| {
            NotMapped::Unmapped(
                "it matches some of the directions of two frames only, which the import does not carry over to MitCad's Move"
                    .to_owned(),
            )
        })?;
        if from_normal.is_some() && to_normal.is_some() {
            return Err(NotMapped::Unmapped(
                "it turns the bodies and moves them along some of the axes only, which is no one step in MitCad"
                    .to_owned(),
            ));
        }
        let way = sub(to, from);
        let mut kept = [0.0; 3];
        for d in directions.into_iter().filter_map(unit) {
            let along = dot(way, d);
            kept = std::array::from_fn(|i| kept[i] + d[i] * along);
        }
        if f.def.get("angle").is_some_and(|v| !v.is_null()) {
            return Err(NotMapped::Unmapped(
                "it moves the bodies along some of the axes only and turns them, which is no one step in MitCad"
                    .to_owned(),
            ));
        }
        let bodies = im.body_ids(&bodies)?;
        let [x, y, z] = kept.map(|v| im.params.unnamed(im.doc, &format!("{v} mm")));
        let def = json!({"type": "move", "bodies": bodies, "copy": false,
            "transform": {"type": "translate_xyz", "x": x, "y": y, "z": z}});
        im.add(&def, Some(&f.name), component)?;
        notes.push("aligned by the file's points (fixed)".to_owned());
        return Ok(Mapped::partial(notes));
    }
    let angle = if f.def.get("angle").is_some_and(|v| !v.is_null()) {
        im.slot(f, "/angle")?
    } else {
        im.params.unnamed(im.doc, "0")
    };
    let bodies = im.body_ids(&bodies)?;
    let mut follows = false;
    let (a, b) = match (from_normal, to_normal) {
        (Some(n1), Some(n2)) => (
            json!({"type": "plane", "plane": {"origin": from, "normal": n1}}),
            json!({"type": "plane", "plane": {"origin": to, "normal": n2}}),
        ),
        // A point straight onto a plane, which MitCad's follows.
        _ => match onto {
            Some(plane) => {
                follows = true;
                (
                    json!({"type": "point", "point": {"point": from}}),
                    json!({"type": "plane", "plane": plane}),
                )
            }
            None => (
                json!({"type": "point", "point": {"point": from}}),
                json!({"type": "point", "point": {"point": to}}),
            ),
        },
    };
    let def = json!({"type": "align", "bodies": bodies, "from": a, "to": b, "flip": flip, "angle": angle});
    im.add(&def, Some(&f.name), component)?;
    notes.push(if follows {
        "aligned from the file's point (fixed)".to_owned()
    } else {
        "aligned by the file's points (fixed)".to_owned()
    });
    Ok(Mapped::partial(notes))
}

fn split<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let s: k::Split = f.typed()?;
    let mut notes = Vec::new();
    let body = im.body(&s.body)?;
    let mut more: Vec<Value> = Vec::new();
    let mut extend = true;
    let tool = if let (Some(sketch), Some(line)) = (s.sketch, &s.line) {
        // One curve, or a chain of them (format 65), run on past the body
        // or cut as drawn.
        let made = im
            .sketches
            .get(&sketch)
            .cloned()
            .ok_or("the sketch did not come in")?;
        let curves: Vec<String> = std::iter::once(line)
            .chain(&s.curves)
            .map(|c| made.curve(c))
            .collect::<Result<_, _>>()?;
        extend = s.extend;
        json!({"sketch": made.uid.to_string(), "curves": curves})
    } else if let Some(tool) = &s.tool {
        match s.tool_sheet.as_deref() {
            // The whole body as it is, and others beside it.
            Some("body") => {
                extend = false;
                for other in im.body_ids(&s.tool_bodies)? {
                    more.push(json!({"body": other}));
                }
                json!({"body": im.body(&tool.body)?.to_string()})
            }
            sheet => {
                extend = sheet != Some("faces");
                for p in later::points(f, "/tool_faces") {
                    let (b, face) = im.face_at(component, Some(&tool.body), p)?;
                    more.push(json!({"body": b.to_string(), "face": face}));
                }
                if !more.is_empty() {
                    // MitCad divides by one tool after another.
                    return Err(NotMapped::Unmapped(
                        "several faces of a body that cut as one sheet, where MitCad's Split Body cuts by one face after another"
                            .to_owned(),
                    ));
                }
                let (b, face) = im.face_at(component, Some(&tool.body), tool.point)?;
                json!({"body": b.to_string(), "face": face})
            }
        }
    } else {
        im.feature_plane(f, &s.plane, "/plane", component, &mut notes)?
    };
    let mut def =
        json!({"type": "split_body", "bodies": [body.to_string()], "tool": tool, "extend": extend});
    if !more.is_empty() {
        def["more_tools"] = json!(more);
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

fn split_face<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let s: k::SplitFace = f.typed()?;
    let mut notes = Vec::new();
    // The faces by their body: one each (format 70), or the feature's.
    let mut by_body: Vec<(BodyUid, Vec<String>)> = Vec::new();
    for (i, p) in s.faces.iter().enumerate() {
        let on = s.face_bodies.get(i).or(s.body.as_ref());
        let (b, face) = im.face_named(
            component,
            on.map(String::as_str),
            *p,
            f.face_names.get(i).map(String::as_str),
        )?;
        match by_body.iter_mut().find(|(body, _)| *body == b) {
            Some((_, faces)) => {
                if !faces.contains(&face) {
                    faces.push(face);
                }
            }
            None => by_body.push((b, vec![face])),
        }
    }
    if by_body.is_empty() {
        return Err("no faces to split".into());
    }
    if by_body.len() > 1 && s.face_bodies.is_empty() {
        return Err("the faces are on several bodies".into());
    }
    // The tools: MitCad splits by a sketch's planar curves at once, by a 3D
    // curve one at a time.
    let mut tools = Vec::new();
    if let Some(sketch) = s.sketch {
        let made = im
            .sketches
            .get(&sketch)
            .cloned()
            .ok_or("the sketch did not come in")?;
        if s.wires.is_empty() {
            tools.push(json!({"sketch": made.uid.to_string(), "curves": []}));
        } else {
            let sp = made
                .spatial
                .as_ref()
                .ok_or("the sketch's 3D curves did not come in")?;
            for wire in &s.wires {
                let curves = sp
                    .wire(wire)
                    .ok_or("a 3D curve it splits along did not come in")?
                    .curves
                    .clone();
                tools.push(json!({"sketch": sp.uid.to_string(), "curves": curves}));
            }
            if s.direction.is_none() {
                return Err(NotMapped::Unmapped(
                    "it carries 3D curves onto its faces along the faces' own mean direction, where MitCad's Split Face sweeps them along a direction given"
                        .to_owned(),
                ));
            }
        }
    } else if let Some(tool) = &s.tool {
        let (b, face) = im.face_at(component, Some(&tool.body), tool.point)?;
        tools.push(json!({"body": b.to_string(), "face": face}));
    } else {
        tools.push(im.feature_plane(f, &s.plane, "/plane", component, &mut notes)?);
    }
    if tools.len() > 1 {
        return Err(NotMapped::Unmapped(
            "several 3D curves that split its faces at once, where MitCad's Split Face takes one"
                .to_owned(),
        ));
    }
    let tool = tools.remove(0);
    // The sketch's curves joined end to end first (format 55): a closed loop
    // cuts along itself only, its curves not extended past their ends.
    let extend = !(s.loops && s.sketch.is_some());
    for (i, (body, faces)) in by_body.iter().enumerate() {
        let mut def = json!({"type": "split_face", "body": body.to_string(), "faces": faces,
            "tool": tool, "extend": extend});
        if let Some(d) = s.direction.filter(|_| s.sketch.is_some()) {
            def["direction"] = json!(d);
        }
        let name = if i == 0 {
            f.name.clone()
        } else {
            format!("{} ({})", f.name, i + 1)
        };
        im.add(&def, Some(&name), component)?;
    }
    Ok(Mapped::partial(notes))
}

fn face_feature<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let mut notes = Vec::new();
    let def = match f.kind.as_str() {
        "offset_face" => {
            let o: k::OffsetFace = f.typed()?;
            let (body, faces) =
                faces_on_one_body(im, component, o.body.as_deref(), &o.faces, &f.face_names)?;
            json!({"type": "offset_face", "body": body.ok_or("no faces")?.to_string(), "faces": faces,
                "distance": im.slot(f, "/distance")?})
        }
        "delete_face" => {
            let d: k::DeleteFace = f.typed()?;
            if !d.heal {
                return Err(NotMapped::Unmapped(
                    "delete face leaving the gap open (a surface body)".to_owned(),
                ));
            }
            let (body, faces) =
                faces_on_one_body(im, component, d.body.as_deref(), &d.faces, &f.face_names)?;
            json!({"type": "delete_face", "body": body.ok_or("no faces")?.to_string(), "faces": faces})
        }
        _ => {
            let r: k::ReplaceFace = f.typed()?;
            let (body, faces) =
                faces_on_one_body(im, component, r.body.as_deref(), &r.faces, &f.face_names)?;
            let target = im.feature_plane(f, &r.target, "/target", component, &mut notes)?;
            json!({"type": "replace_face", "body": body.ok_or("no faces")?.to_string(), "faces": faces,
                "target": target, "tangent_chain": false})
        }
    };
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

fn remove<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let r: k::Remove = f.typed()?;
    let def = json!({"type": "remove_body", "bodies": im.body_ids(&r.bodies)?});
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::parametric())
}

fn loft<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let l: k::Loft = f.typed()?;
    if !l.rails.is_empty() {
        // Format 28: a ruled loft whose sections follow guide rails.
        return Err(NotMapped::Unmapped(
            "a ruled loft along guide rails, which MitCad lofts only smooth".to_owned(),
        ));
    }
    let mut sections = Vec::new();
    for s in &l.sections {
        if !s.loop_3d.is_empty() {
            return Err(NotMapped::Unmapped(
                "a section drawn as a loop of 3D curves, where MitCad's solid loft takes a sketch's profile, a face or a point"
                    .to_owned(),
            ));
        }
        match &s.point {
            Some(_) if s.tip.as_deref() == Some("tangent") => {
                return Err(NotMapped::Unmapped(
                    "it closes at its point in a dome, whose walls the file does not describe, where the import's loft runs straight to the point"
                        .to_owned(),
                ));
            }
            Some(p) => {
                let made = im
                    .sketches
                    .get(&s.sketch)
                    .cloned()
                    .ok_or("a section's sketch did not come in")?;
                sections.push(json!({"type": "point", "point": {"sketch": made.uid.to_string(), "point": made.point(p)?}}));
            }
            None => {
                let regions = im.profiles(s.sketch, &s.profiles)?;
                let [region] = regions.as_slice() else {
                    return Err(NotMapped::Failed(format!(
                        "a loft section of {} profiles",
                        regions.len()
                    )));
                };
                sections.push(json!({"type": "profile", "sketch": region["sketch"], "region": region["region"]}));
            }
        }
    }
    let mut notes = Vec::new();
    let sketches: Vec<Option<u64>> = l
        .sections
        .iter()
        .map(|s| s.point.is_none().then_some(s.sketch))
        .collect();
    let matching = im.loft_matches(f, &sketches, &mut notes)?;
    let (operation, participants) = im.operation(l.operation, &l.targets, component)?;
    let mut def = json!({"type": "loft", "sections": sections, "ruled": true,
        "operation": operation, "participants": participants});
    if !matching.is_empty() {
        def["matching"] = json!(matching);
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

fn sweep<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let s: k::Sweep = f.typed()?;
    let mut notes = Vec::new();
    let def = sweep_def(im, f, &s, None, component, &mut notes)?;
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

/// The definition of a sweep; `profiles` instead of the file's selection
/// (a surface sweep's, mitcad#455).
pub(super) fn sweep_def<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    s: &k::Sweep,
    profiles: Option<Vec<Value>>,
    component: ComponentUid,
    notes: &mut Vec<String>,
) -> Result<Value, NotMapped> {
    let profiles = match profiles {
        Some(profiles) => profiles,
        None => im.profiles(s.sketch, &s.profiles)?,
    };
    let path = match (&s.path_body, s.path_edges.as_slice()) {
        // A chain of a body's edges, a point on each (format 53).
        (Some(name), [_, ..]) => im.edge_path(name, &s.path_edges, component)?,
        _ => im.curve_path(s.path_sketch, &s.path, component)?,
    };
    let mut rails = Vec::new();
    for rail in s.rails.iter().take(3) {
        rails.push(im.curve_path(rail.sketch, &rail.curves, component)?);
    }
    let orientation = match &s.orientation {
        Some(Value::String(o)) if o == "parallel" => "parallel",
        Some(Value::Object(_)) => {
            notes.push("the profile's turn about the path follows the path, not the file's fixed direction".to_owned());
            "perpendicular"
        }
        _ => "perpendicular",
    };
    let (operation, participants) = im.operation(s.operation, &s.targets, component)?;
    let mut def = json!({"type": "sweep", "profiles": profiles,
        "path": path, "orientation": orientation,
        "operation": operation, "participants": participants});
    if s.twist.is_some() {
        def["twist_angle"] = json!(im.slot(f, "/twist")?);
    }
    // The end scale and the second rail (mitcad#464).
    if s.scale.is_some() {
        def["end_scale"] = json!(im.slot(f, "/scale")?);
    }
    match rails.as_slice() {
        [] => {}
        [rail] | [rail, _] => {
            def["guide_rail"] = rail.clone();
            if let Some(second) = rails.get(1) {
                def["guide_rail2"] = second.clone();
            }
            def["profile_scaling"] = json!(s.rail_fit.as_deref().unwrap_or("scale"));
            // A rail's point is where it crosses the plane square to the
            // path (mitcad#469), as the file's sweep takes it.
            def["rail_point"] = json!("plane");
        }
        _ => {
            return Err(NotMapped::Failed(
                "a sweep of more than two rails".to_owned(),
            ));
        }
    }
    Ok(def)
}

fn pipe<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let p: k::Pipe = f.typed()?;
    let path = match &p.path_body {
        Some(name) if !p.path_edges.is_empty() => im.edge_path(name, &p.path_edges, component)?,
        _ => im
            .sketches
            .get(&p.path_sketch)
            .ok_or("the path's sketch did not come in")?
            .path(&p.path)?,
    };
    let (operation, participants) = im.operation(p.operation, &p.targets, component)?;
    let mut def = json!({"type": "pipe", "path": path,
        "section": "circular", "size": im.slot(f, "/diameter")?,
        "operation": operation, "participants": participants});
    if p.wall.is_some() {
        def["thickness"] = json!(im.slot(f, "/wall")?);
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::parametric())
}

fn coil<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let c: k::Coil = f.typed()?;
    if c.sketch.is_some() {
        // Format 36: the section is a sketch's profile, swept about the axis.
        return Err(NotMapped::Unmapped(
            "its section is the profile of a sketch, and MitCad's coil sweeps a circle, a square or a triangle"
                .to_owned(),
        ));
    }
    let mut notes = Vec::new();
    let base = im.position(&c.base)?;
    let direction = im.direction(&c.axis)?;
    let mut axis = direction.now;
    if later::has(f, "/axis_ref") {
        notes.push("its axis stays where the picked one is now".to_owned());
    }
    if direction.follows.is_some() {
        notes.push("its axis keeps the direction its expressions give it now".to_owned());
    }
    // SolidCraft starts at +x (a perpendicular direction when the axis is
    // x) and turns about the axis; the plane's x axis is that direction.
    let x = if axis[0].abs() > 0.9 {
        unit(cross(axis, [0.0, 0.0, 1.0])).unwrap_or([0.0, 1.0, 0.0])
    } else {
        unit(mitcad_import_base::geom::sub(
            [1.0, 0.0, 0.0],
            mitcad_import_base::geom::scale(axis, axis[0]),
        ))
        .unwrap_or([1.0, 0.0, 0.0])
    };
    // Against its axis (format 77), from the same start, with the same hand.
    if later::has(f, "/reversed") {
        axis = axis.map(|v| -v);
    }
    // At its base point, which follows its expressions (mitcad#7141),
    // turned by its start angle about the axis.
    let point = im.point_reference(&base, component)?;
    let mut at = json!({"point": point,
        "plane": {"origin": [0.0, 0.0, 0.0], "normal": axis, "x_axis": x}});
    if c.start_angle.is_some() {
        at["angle"] = json!(im.slot(f, "/start_angle")?);
    }
    // An equilateral triangle, its point toward the axis (format 75): the
    // file's size is its side, MitCad's its height. The other sections'
    // sizes are the same.
    let (section, size) = match c.section.as_deref() {
        Some("square") => ("square", im.slot(f, "/section_size")?),
        Some("triangle") => (
            "triangular_internal",
            im.slot_of(f, "/section_size", |n| format!("{n} * sqrt(3) / 2"))?,
        ),
        _ => ("circular", im.slot(f, "/section_size")?),
    };
    let position = match c.position {
        -1 => "inside",
        1 => "outside",
        _ => "on_center",
    };
    let (operation, participants) = im.operation(c.operation, &c.targets, component)?;
    let def = json!({"type": "coil", "at": at,
        "diameter": im.slot(f, "/diameter")?,
        "helix": {"type": "revolutions_and_pitch", "revolutions": im.slot(f, "/turns")?, "pitch": im.slot(f, "/pitch")?},
        "angle": im.params.unnamed(im.doc, "0"), "clockwise": c.clockwise, "section": section, "section_position": position,
        "section_size": size, "operation": operation, "participants": participants});
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

fn rib<K: Kernel>(im: &mut Importer<'_, '_, K>, f: &Feature, component: ComponentUid) -> MapResult {
    let r: k::Rib = f.typed()?;
    let mut notes = Vec::new();
    let s = im
        .sketches
        .get(&r.sketch)
        .cloned()
        .ok_or("the sketch did not come in")?;
    let curves: Vec<String> = r
        .curves
        .iter()
        .map(|c| s.curve(c))
        .collect::<Result<_, _>>()?;
    let extent = match r.depth {
        Some(_) => json!({"type": "depth", "depth": im.slot(f, "/depth")?}),
        None => json!({"type": "to_next"}),
    };
    let kind = if r.web || r.normal { "web" } else { "rib" };
    if r.normal && !r.web {
        notes.push("a rib along the sketch normal is a web".to_owned());
    }
    let mut def = json!({"type": kind, "curves": {"sketch": s.uid.to_string(), "curves": curves},
        "thickness": im.slot(f, "/thickness")?, "extent": extent, "flip": r.flip});
    if kind == "rib" {
        def["thickness_location"] = json!("symmetric");
    }
    // The curves' open ends run on until they meet the body (format 58).
    if r.extend {
        def["extend_ends"] = json!(true);
    }
    im.add(&def, Some(&f.name), component)?;
    // To both sides of its curves (format 69), each side to the next face
    // or the depth: a second wall the other way.
    if r.symmetric {
        def["flip"] = json!(!r.flip);
        def["thickness"] = json!(im.slot(f, "/thickness")?);
        if r.depth.is_some() {
            def["extent"]["depth"] = json!(im.slot(f, "/depth")?);
        }
        im.add(&def, Some(&format!("{} (other side)", f.name)), component)?;
    }
    Ok(Mapped::partial(notes))
}

/// A cell grid (formats 56 and 57; mitcad#2238): MitCad's `cell_grid` with
/// the file's profiles, shape, sides, rows of dots, size, web, angle,
/// anchor (a point that follows its expressions), edge cells and the
/// keep-outs' own (mitcad#4775), margin, depth (a symmetric one, the
/// file's total, half to each side) or through all, direction and targets.
/// What differs is a note: snapped edge cells are cut along the cells' own
/// lines where the file also moves straight edges onto the lattice's lines;
/// no snap inset; a margin only with whole cells, as the file has it.
fn cell_grid<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let g: k::CellGrid = f.typed()?;
    if let Some(mode) = g.mode.as_deref().filter(|m| *m != "cut") {
        return Err(NotMapped::Unmapped(format!(
            "its cells are not cut (mode `{mode}`), and MitCad's cell grid cuts"
        )));
    }
    let mut notes = Vec::new();
    let profiles = im.profiles(g.sketch, &g.profiles)?;
    // The anchor follows its expressions (mitcad#7141): before the grid's
    // own slots.
    let anchor = match &g.anchor {
        Some(anchor) => {
            let at = im.position(anchor)?;
            Some(im.point_reference(&at, component)?)
        }
        None => None,
    };
    let mut def = json!({"type": "cell_grid", "profiles": profiles,
        "size": im.slot(f, "/size")?, "web": im.slot(f, "/web")?});
    let shape = g.shape.as_deref().unwrap_or("hexagon");
    if !matches!(
        shape,
        "hexagon" | "square" | "triangle" | "circle" | "polygon"
    ) {
        return Err(NotMapped::Failed(format!("cell shape `{shape}`")));
    }
    def["shape"] = json!(shape);
    if shape == "polygon" && g.sides.is_some() {
        def["sides"] = json!(im.slot(f, "/sides")?);
    }
    match g.dot_grid.as_deref() {
        None | Some("hexagonal") => {}
        Some("square") => def["rows"] = json!("square"),
        Some(other) => return Err(NotMapped::Failed(format!("dot grid `{other}`"))),
    }
    if g.angle.is_some() {
        def["angle"] = json!(im.slot(f, "/angle")?);
    }
    let clip = g.clip.as_deref().unwrap_or("snap");
    if !matches!(clip, "whole" | "snap" | "free") {
        return Err(NotMapped::Failed(format!("edge cells `{clip}`")));
    }
    def["clip"] = json!(clip);
    if clip == "snap" {
        notes.push(
            "snapped edge cells are cut along the cells' own lines; the field's straight edges \
             are not moved onto the lattice's lines"
                .to_owned(),
        );
    }
    // The keep-outs' own edge cells (mitcad#4775): the loops nested in the
    // field, as the file's keep-outs are.
    if let Some(own) = g.keepout_clip.as_deref().filter(|own| *own != clip) {
        if !matches!(own, "whole" | "snap" | "free") {
            return Err(NotMapped::Failed(format!("keep-out edge cells `{own}`")));
        }
        def["keepout_clip"] = json!(own);
    }
    let nonzero = |e: &Option<k::Expr>| {
        e.as_ref().is_some_and(|e| {
            mitcad_solidcraft::expr::literal(e.as_str(), 1.0).is_none_or(|v| v != 0.0)
        })
    };
    if nonzero(&g.snap_inset) {
        notes.push(
            "its snap inset is left out: MitCad does not move edges onto the lattice".to_owned(),
        );
    }
    if g.margin.is_some() {
        if clip == "whole" {
            def["margin"] = json!(im.slot(f, "/margin")?);
            if nonzero(&g.margin) && g.keepout_clip.as_deref() == Some("snap") {
                notes.push(
                    "its margin is kept from the keep-outs' snapped edge cells too, not only from \
                     the whole ones"
                        .to_owned(),
                );
            }
        } else if nonzero(&g.margin) {
            notes.push(format!(
                "its margin is left out: the file keeps one only with whole cells, not {clip}"
            ));
        }
    }
    if g.through_all {
        def["through_all"] = json!(true);
    } else if g.depth.is_some() {
        def["depth"] = json!(if g.direction == Direction::Symmetric {
            im.slot_of(f, "/depth", |e| format!("({e}) / 2"))?
        } else {
            im.slot(f, "/depth")?
        });
    } else {
        return Err(NotMapped::Failed("a cell grid with no depth".to_owned()));
    }
    def["direction"] = json!(match g.direction {
        Direction::Positive => "positive",
        Direction::Negative => "negative",
        Direction::Symmetric => "symmetric",
    });
    if let Some(anchor) = anchor {
        def["anchor"] = anchor;
    }
    if !g.targets.is_empty() {
        def["targets"] = json!(im.body_ids(&g.targets)?);
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(if notes.is_empty() {
        Mapped::parametric()
    } else {
        Mapped::partial(notes)
    })
}

/// A living hinge (format 93; mitcad#7214): MitCad's `living_hinge`, whose
/// planner is the file's own, so that the slits lie where the file has
/// them: the profiles, every size with its expression (a slot width left
/// out is the file's default, 0.2 mm), the angle, the anchor (a point that
/// follows its expressions, mitcad#7374), the edge slits, the margin and the
/// targets, through the whole plate.
fn living_hinge<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let h: k::LivingHinge = f.typed()?;
    let profiles = im.profiles(h.sketch, &h.profiles)?;
    // The anchor follows its expressions, as a cell grid's: before the
    // hinge's own slots.
    let anchor = match &h.anchor {
        Some(anchor) => {
            let at = im.position(anchor)?;
            Some(im.point_reference(&at, component)?)
        }
        None => None,
    };
    let mut def = json!({"type": "living_hinge", "profiles": profiles,
        "slit_length": im.slot(f, "/slot_length")?, "gap": im.slot(f, "/bridge")?,
        "pitch": im.slot(f, "/row_spacing")?, "through_all": true});
    def["slit_width"] = match h.slot_width {
        Some(_) => json!(im.slot(f, "/slot_width")?),
        // Under a name past the file's: one of MitCad's own could be the angle's.
        None => json!(im.params.unnamed(im.doc, "0.2 mm")),
    };
    if h.angle.is_some() {
        def["angle"] = json!(im.slot(f, "/angle")?);
    }
    if h.margin.is_some() {
        def["margin"] = json!(im.slot(f, "/margin")?);
    }
    let clip = h.clip.as_deref().unwrap_or("run_out");
    if !matches!(clip, "run_out" | "shorten" | "whole") {
        return Err(NotMapped::Failed(format!("edge slots `{clip}`")));
    }
    def["edge_slits"] = json!(clip);
    if let Some(anchor) = anchor {
        def["anchor"] = anchor;
    }
    if !h.targets.is_empty() {
        def["targets"] = json!(im.body_ids(&h.targets)?);
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::parametric())
}

/// An emboss (mitcad#458): Mitcad's emboss on the cylindrical wall the
/// file's face picks (found by its persistent name or at its point), else
/// from the sketch plane; a deboss sinks.
fn emboss<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let e: k::Emboss = f.typed()?;
    let mut notes = Vec::new();
    let profiles = im.profiles(e.sketch, &e.profiles)?;
    let mut def = json!({"type": "emboss", "profiles": profiles, "depth": im.slot(f, "/depth")?,
        "mode": if e.deboss { "sink" } else { "raise" }});
    if let Some(face) = &e.face {
        if !face.path.is_empty() || !face.author_path.is_empty() {
            notes.push(
                "the wall is found at its point in the feature's component (the file's \
                 occurrence paths to it are not translated)"
                    .to_owned(),
            );
        }
        let (body, name) = im.face_named(
            component,
            Some(&face.body),
            face.at,
            f.face_names.first().map(String::as_str),
        )?;
        def["face"] = json!({"body": body.to_string(), "face": name});
    } else if !e.targets.is_empty() {
        def["participants"] = json!(im.body_ids(&e.targets)?);
    }
    // Its outline turned about the middle of its bounds (format 79).
    if later::has(f, "/angle") {
        def["rotation_angle"] = json!(im.slot(f, "/angle")?);
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

/// A box around bodies grown by a margin (mitcad#460): `bounding_solid`
/// over the bodies the file names, or every body of the component when
/// it names none, the margin its input's parameter. Its body is named as
/// SolidCraft names it (`Importer::new_body_name`).
fn bounding_solid<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let b: k::BoundingSolid = f.typed()?;
    let mut notes = Vec::new();
    // Its component's envelope (format 63): every body placed inside the
    // component, its subcomponents' too. MitCad's box of no bodies is that
    // of the component's own bodies, the same where it has none placed in
    // it.
    if b.contents {
        if im.design.components.iter().any(|c| c.parent == f.component) {
            return Err(NotMapped::Unmapped(
                "it bounds every body placed inside its component, its subcomponents' too, where MitCad's bounding solid bounds bodies of its own component"
                    .to_owned(),
            ));
        }
        let def = json!({"type": "bounding_solid", "bodies": [],
            "margin": margin_slot(im, f, &b)?});
        im.add(&def, Some(&f.name), component)?;
        return Ok(Mapped::parametric());
    }
    if b.bodies.is_empty()
        && im.doc.bodies().iter().any(|body| {
            im.doc
                .body_component(body.uid)
                .is_some_and(|c| c != component)
        })
    {
        notes
            .push("bounds only its own component's bodies (the file bounds every body)".to_owned());
    }
    let def = json!({"type": "bounding_solid", "bodies": im.body_ids(&b.bodies)?,
        "margin": margin_slot(im, f, &b)?});
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

/// A bounding solid's margin: its `margin`, or its six side margins
/// (format 58) where they are one expression; MitCad's box grows by one
/// margin on every side.
fn margin_slot<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    b: &k::BoundingSolid,
) -> Result<String, NotMapped> {
    match &b.margins {
        None => Ok(im.slot(f, "/margin")?),
        Some(sides) if sides.iter().all(|s| s.as_str() == sides[0].as_str()) => {
            Ok(im.slot(f, "/margins/0")?)
        }
        Some(_) => Err(NotMapped::Unmapped(
            "a margin of its own on each side, where MitCad's bounding solid grows the box by one margin on every side"
                .to_owned(),
        )),
    }
}

/// Boundary Fill (mitcad#457): `boundary_fill` with the file's tools and
/// points. Its join, cut or intersection works on the feature's
/// participants (it has no targets of its own; `*`, none, means all
/// bodies); the tools it removes are gone before the operation, so they
/// are no participants.
fn boundary_fill<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let b: k::BoundaryFill = f.typed()?;
    let mut notes = Vec::new();
    // Planes that bound the cells too (format 75).
    let mut planes = Vec::new();
    for (i, plane) in b.planes.iter().enumerate() {
        planes.push(im.feature_plane(f, plane, &format!("/planes/{i}"), component, &mut notes)?);
    }
    let tools = im.body_ids(&b.tools)?;
    let mut def = json!({"type": "boundary_fill", "tools": tools, "cells": b.cells,
        "operation": b.operation.as_str(), "remove_tools": b.remove_tools});
    if b.operation != Operation::NewBody {
        let mut participants = im.body_ids(&f.participants)?;
        if b.remove_tools {
            participants.retain(|p| !tools.contains(p));
        }
        def["participants"] = json!(participants);
    }
    if !planes.is_empty() {
        def["planes"] = json!(planes);
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}
