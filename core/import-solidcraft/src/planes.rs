// SPDX-License-Identifier: MIT
//! The file's planes (`PlaneRef`) as MitCad plane references, and the
//! frame a sketch on one has.
//!
//! - The origin planes are MitCad's (XY and XZ have the same axes in both;
//!   YZ's sketch axes differ, which the sketch's frame takes up).
//! - An offset plane, a plane turned about a line in it and a construction
//!   plane are construction planes, so they follow their parameters; their
//!   bases first. A face is the face found at the file's pick point; the
//!   plane the file stored for it gives the sketch its frame on it.
//! - Midplanes, planes through two edges or three points, tangent planes
//!   and planes along a path are the construction planes of the same
//!   definitions; a plane through a line square to another plane is a
//!   Plane at Angle a quarter turn about the line, a plane through a point
//!   square to a line (format 64) a plane normal to the line moved through
//!   the point (to a construction axis or a round face's or edge's axis a
//!   Plane Normal to Line, mitcad#3981), a plane turned through the whole
//!   axis (format 74) a Plane at Angle, and a plane lying along a path
//!   (format 80) a Plane Lying Along Path (`along.rs`, mitcad#3969,
//!   mitcad#3981); a plane placed by expressions goes through a point that
//!   follows them, and a plane turned about a line follows that line's
//!   origin (mitcad#7141, [`super::positions`]). A plane turned about a
//!   line outside a base whose distance from the line the import cannot
//!   write as an expression is fixed where it is now (the report says so).
//! - A point snapped to the centre or middle of an edge, a face or a
//!   sketch curve is the edge or sketch point that resolves to it
//!   ([`super::snaps`]).
//!
//! A sketch's frame: SolidCraft's frame of the plane (origin and axes,
//! component coordinates) expressed in the frame MitCad gives the plane.
//! Where SolidCraft's frame is not stored or derived exactly (a midplane's
//! or a tangent plane's), MitCad's frame is taken, with a note.

use mitcad_model::{ComponentUid, Datum, GeomRef, Kernel, Transform};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::document::{Mat, apply_point, apply_vector, mat_mul};
use mitcad_solidcraft::inputs::Kind;
use mitcad_solidcraft::kinds::{GeoRef, Plane, PlaneRef};
use serde_json::{Value, json};

use super::Importer;
use super::positions::Linear;
use mitcad_import_base::geom::{add, cross, dot, norm, scale, sub, unit};

pub(crate) use mitcad_vec3::Vec3;

/// A frame: origin and unit axes (normal x × y), component coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    pub o: Vec3,
    pub x: Vec3,
    pub y: Vec3,
}

impl Frame {
    pub const XY: Frame = Frame {
        o: [0.0; 3],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
    };

    pub fn normal(&self) -> Vec3 {
        cross(self.x, self.y)
    }

    pub fn of(p: &Plane) -> Frame {
        let x = unit(p.x_dir).unwrap_or([1.0, 0.0, 0.0]);
        let n = unit(cross(x, p.y_dir)).unwrap_or([0.0, 0.0, 1.0]);
        Frame {
            o: p.origin,
            x,
            y: cross(n, x),
        }
    }

    pub fn point(&self, p: [f64; 2]) -> Vec3 {
        add(self.o, add(scale(self.x, p[0]), scale(self.y, p[1])))
    }

    pub fn direction(&self, d: [f64; 2]) -> Vec3 {
        add(scale(self.x, d[0]), scale(self.y, d[1]))
    }

    /// `other` in this frame's coordinates (x, y, normal), as a sketch's
    /// `frame`; None when they are the same.
    pub fn relative(&self, other: &Frame) -> Option<(Vec3, Vec3, Vec3)> {
        let n = self.normal();
        let local = |v: Vec3| [dot(v, self.x), dot(v, self.y), dot(v, n)];
        let (o, x, y) = (local(sub(other.o, self.o)), local(other.x), local(other.y));
        let same = norm(o) < 1e-9
            && norm(sub(x, [1.0, 0.0, 0.0])) < 1e-12
            && norm(sub(y, [0.0, 1.0, 0.0])) < 1e-12;
        (!same).then_some((o, x, y))
    }

    /// Turned by `angle` (right-handed) about the line through `origin`
    /// along `axis`.
    fn rotated(&self, origin: Vec3, axis: Vec3, angle: f64) -> Frame {
        let k = unit(axis).unwrap_or([0.0, 0.0, 1.0]);
        let rot = |v: Vec3| {
            let (c, s) = (angle.cos(), angle.sin());
            add(
                add(scale(v, c), scale(cross(k, v), s)),
                scale(k, dot(k, v) * (1.0 - c)),
            )
        };
        Frame {
            o: add(origin, rot(sub(self.o, origin))),
            x: rot(self.x),
            y: rot(self.y),
        }
    }
}

/// The import's geometric tolerance (mm): a saved plane nearer its face
/// than this is on it.
const ON_FACE: f64 = 0.01;

/// `saved`, a face sketch's plane as the file saved it, moved along the
/// normal of `face` (the face's plane now) onto it; its place in the plane
/// and its axes stay. A saved plane at an angle to the face is left as it
/// is.
fn on_face(saved: Frame, face: &Frame, notes: &mut Vec<String>) -> Frame {
    let n = face.normal();
    let parallel = unit(saved.normal()).is_some_and(|s| dot(s, n).abs() >= 1.0 - 1e-9);
    let off = dot(sub(saved.o, face.o), n);
    if !parallel || off.abs() < 1e-9 {
        return saved;
    }
    if off.abs() > ON_FACE {
        notes.push(
            "it lies on its face where the face is now: the file had kept its plane where the face was when the sketch was drawn"
                .to_owned(),
        );
    }
    Frame {
        o: sub(saved.o, scale(n, off)),
        ..saved
    }
}

/// SolidCraft's origin planes (`crates/geom/src/plane.rs`).
pub(crate) fn origin_frame(name: &str) -> Option<(&'static str, Frame)> {
    match name.to_ascii_uppercase().as_str() {
        "XY" | "TOP" => Some(("xy", Frame::XY)),
        "XZ" | "FRONT" => Some((
            "xz",
            Frame {
                o: [0.0; 3],
                x: [1.0, 0.0, 0.0],
                y: [0.0, 0.0, -1.0],
            },
        )),
        "YZ" | "RIGHT" => Some((
            "yz",
            Frame {
                o: [0.0; 3],
                x: [0.0, 1.0, 0.0],
                y: [0.0, 0.0, 1.0],
            },
        )),
        _ => None,
    }
}

/// A plane made: its MitCad reference and SolidCraft's frame of it.
pub(crate) struct PlaneMade {
    pub geom: Value,
    pub world: Option<Frame>,
    pub notes: Vec<String>,
}

/// A sketch's plane: the reference, the sketch's frame in it.
pub(crate) struct SketchPlane {
    pub geom: Value,
    pub frame: Option<(Vec3, Vec3, Vec3)>,
    pub world: Option<Frame>,
    pub notes: Vec<String>,
}

impl<K: Kernel> Importer<'_, '_, K> {
    pub(super) fn plane_for_sketch<'n>(
        &mut self,
        p: &PlaneRef,
        shift: Option<Vec3>,
        names: &mut impl Iterator<Item = &'n str>,
        component: ComponentUid,
    ) -> Result<SketchPlane, String> {
        let mut made = self.plane_ref(p, names, component, None)?;
        let mitcad = self.mitcad_frame(&made.geom)?;
        let world = match made.world {
            Some(w) => w,
            None => {
                made.notes
                    .push("the sketch's frame on its plane is MitCad's".to_owned());
                mitcad
            }
        };
        // A sketch attached to a face (its `anchor`) lies on the face where
        // the face is now: SolidCraft finds its plane on the face again each
        // time it evaluates and keeps the saved plane only as a record
        // (`resolve_face_anchor_noted`, `crates/doc/src/face_anchor.rs`). A
        // saved plane the face has since moved away from along its normal
        // (an edit of what built the face) would put the sketch beside the
        // face, its features cutting or joining nothing there (mitcad#5520).
        let world = match p {
            PlaneRef::Face {
                anchor: Some(_), ..
            } => on_face(world, &mitcad, &mut made.notes),
            _ => world,
        };
        // A pasted sketch may lie beside its plane (format 102).
        let world = Frame {
            o: add(world.o, shift.unwrap_or_default()),
            ..world
        };
        Ok(SketchPlane {
            frame: mitcad.relative(&world),
            geom: made.geom,
            world: Some(world),
            notes: made.notes,
        })
    }

    /// MitCad's frame of a plane reference now.
    pub(super) fn mitcad_frame(&self, geom: &Value) -> Result<Frame, String> {
        let g: GeomRef =
            serde_json::from_value(geom.clone()).map_err(|e| format!("plane {geom}: {e}"))?;
        let p = self.doc.resolve_plane(&g)?;
        // A face of another component's body is found in that component's
        // coordinates; the sketch sees it moved into its own (mitcad#4893).
        let t = self.cross_transform(geom).unwrap_or(Transform::IDENTITY);
        Ok(Frame {
            o: t.apply_point(p.origin),
            x: t.apply_vector(p.x_axis),
            y: t.apply_vector(p.y_axis),
        })
    }

    /// A plane as a MitCad reference; `final_name` names the construction
    /// plane it becomes, when it is the feature of the file itself (else
    /// helpers are hidden). `names` are the parameter names of the plane's
    /// offsets and angles, outermost first.
    pub(super) fn plane_ref<'n>(
        &mut self,
        p: &PlaneRef,
        names: &mut impl Iterator<Item = &'n str>,
        component: ComponentUid,
        final_name: Option<&str>,
    ) -> Result<PlaneMade, String> {
        let mut notes = Vec::new();
        let made = match p {
            PlaneRef::Origin { name } => {
                let (g, frame) =
                    origin_frame(name).ok_or_else(|| format!("no origin plane {name}"))?;
                if let Some(n) = final_name {
                    let def = json!({"type": "construction_plane",
                        "definition": {"type": "offset", "plane": g, "distance": 0}});
                    let uid = self.add(&def, Some(n), component)?;
                    return Ok(PlaneMade {
                        geom: json!(uid.to_string()),
                        world: Some(frame),
                        notes,
                    });
                }
                PlaneMade {
                    geom: json!(g),
                    world: Some(frame),
                    notes,
                }
            }
            PlaneRef::Custom { plane } => {
                let frame = Frame::of(plane);
                self.fixed_plane(&frame, component, final_name)?
            }
            PlaneRef::Placed {
                origin,
                x_dir,
                y_dir,
            } => {
                let o = self.position(origin)?;
                let frame = Frame::of(&Plane {
                    origin: o.now,
                    x_dir: *x_dir,
                    y_dir: *y_dir,
                });
                if o.is_fixed() {
                    self.fixed_plane(&frame, component, final_name)?
                } else {
                    // Through the point its expressions give, along the
                    // file's axes (mitcad#7141): its frame moves with it.
                    let through = self.plane_at(&o, frame.x, frame.y, component)?;
                    let def = json!({"type": "construction_plane", "definition": through});
                    let uid = self.add_plane(&def, component, final_name)?;
                    PlaneMade {
                        geom: json!(uid),
                        world: Some(frame),
                        notes,
                    }
                }
            }
            PlaneRef::Offset { base, distance } => {
                let name = names.next();
                let base = self.plane_ref(base, names, component, None)?;
                notes.extend(base.notes);
                let slot = self
                    .params
                    .slot(self.doc, name, distance.as_str(), Kind::Length)?;
                let def = json!({"type": "construction_plane",
                    "definition": {"type": "offset", "plane": base.geom, "distance": slot}});
                let uid = self.add_plane(&def, component, final_name)?;
                // Its height over the origin follows the offset's own
                // parameter (mitcad#7141).
                if let Some(height) = self.plane_height(&base.geom) {
                    let distance = match name.filter(|n| !n.is_empty()) {
                        Some(n) => Linear::term(self.params.mitcad_name(n)),
                        None => self.linear(distance.as_str())?,
                    };
                    self.plane_heights
                        .insert(uid.clone(), height.plus(&distance));
                }
                let d = self
                    .params
                    .value(self.doc, distance.as_str(), Kind::Length)?;
                PlaneMade {
                    geom: json!(uid),
                    world: base.world.map(|w| Frame {
                        o: add(w.o, scale(w.normal(), d)),
                        ..w
                    }),
                    notes,
                }
            }
            PlaneRef::ThroughPoint { base, point } => {
                let base = self.plane_ref(base, names, component, None)?;
                notes.extend(base.notes);
                let point = self.geo(point, component, &mut notes)?;
                let mut made = self.constructed(
                    json!({"type": "offset_through_point", "plane": base.geom, "point": point}),
                    component,
                    final_name,
                    notes,
                )?;
                // SolidCraft's plane through a point keeps its base's axes,
                // moved along the base's normal through the point
                // (`plane_through_point`, `crates/kernel/src/datum.rs`), not
                // MitCad's frame of the plane: a sketch on it is drawn in
                // those axes (mitcad#5520: a YZ plane's sketch came in a
                // quarter turn about the plane's normal).
                if let Some(w) = base.world {
                    let now = self.mitcad_frame(&made.geom)?;
                    let n = unit(w.normal()).unwrap_or([0.0, 0.0, 1.0]);
                    let d = dot(sub(now.o, w.o), n);
                    made.world = Some(Frame {
                        o: add(w.o, scale(n, d)),
                        ..w
                    });
                    made.notes
                        .retain(|n| n != "the frame of the plane is MitCad's");
                }
                made
            }
            PlaneRef::AtAngle {
                base,
                axis_origin,
                axis_dir,
                angle,
                line,
                direction_only,
                pivot,
                through_axis,
                auto_base,
            } => {
                let name = names.next();
                // No plane was picked (format 93): XY, or XZ while the axis
                // is square to XY.
                let upright = unit(*axis_dir).is_some_and(|d| d[2].abs() > 1.0 - 1e-9);
                let base = if *auto_base && upright {
                    self.plane_ref(
                        &PlaneRef::Origin {
                            name: "XZ".to_owned(),
                        },
                        names,
                        component,
                        None,
                    )?
                } else {
                    self.plane_ref(base, names, component, None)?
                };
                notes.extend(base.notes);
                let a = self.params.value(self.doc, angle.as_str(), Kind::Angle)?;
                // The axis's origin may be length expressions (format 59),
                // which the axis follows (mitcad#7141).
                let axis_at = self.position(axis_origin)?;
                let axis_origin: [f64; 3] = axis_at.now;
                // Only the axis's direction, projected onto the base, about
                // the line through the pivot or the base's origin (format
                // 51): that line, fixed where it is now.
                let (axis_origin, axis_dir, line) = if *direction_only {
                    let w = base
                        .world
                        .ok_or("a plane turned about a direction, on a plane without a frame")?;
                    let n = w.normal();
                    let d = unit(sub(*axis_dir, scale(n, dot(*axis_dir, n))))
                        .ok_or("the turn's direction is square to the plane")?;
                    let p = match pivot.as_deref() {
                        None => w.o,
                        Some(GeoRef::Point { p }) => *p,
                        Some(GeoRef::Origin) => [0.0; 3],
                        Some(GeoRef::Vertex { at, .. }) => *at,
                        // A snap point (format 55, mitcad#3967): where
                        // the file snapped it.
                        Some(GeoRef::Snap { at, .. }) => *at,
                        Some(_) => {
                            return Err(
                                "a plane turned about a direction through a pivot of a kind this import does not resolve"
                                    .to_owned(),
                            );
                        }
                    };
                    if pivot
                        .as_deref()
                        .is_some_and(|g| matches!(g, GeoRef::Vertex { .. } | GeoRef::Snap { .. }))
                    {
                        notes.push("the point it turns about is fixed where it is now".to_owned());
                    }
                    let o = sub(p, scale(n, dot(sub(p, w.o), n)));
                    (o, d, None)
                } else {
                    (axis_origin, *axis_dir, line.clone())
                };
                let (axis_origin, axis_dir, line) = (&axis_origin, &axis_dir, &line);
                // Through the whole axis (format 74): the base brought onto
                // it first, as MitCad's Plane at Angle brings its plane onto
                // the line (the same plane; SolidCraft's frame kept).
                let onto = *through_axis && !*direction_only;
                let turned_base = match base.world {
                    Some(w) if onto => Some(onto_line(&w, *axis_origin, *axis_dir).ok_or(
                        "the axis is square to the plane, so no plane at an angle from it goes through the axis",
                    )?),
                    other => other,
                };
                let world = turned_base.map(|w| w.rotated(*axis_origin, *axis_dir, a));
                // MitCad turns a plane about a line in it.
                let in_plane = onto
                    || base.world.is_some_and(|w| {
                        let n = w.normal();
                        dot(sub(*axis_origin, w.o), n).abs() < 1e-6
                            && unit(*axis_dir).is_some_and(|d| dot(d, n).abs() < 1e-9)
                    });
                // Where the line may leave the base, or lies off it already:
                // the base is brought onto the line, turned, and moved back
                // as far along its turned normal, which is the base turned
                // about the line. `off` is how far the line lies from the
                // base along MitCad's normal of it.
                let follows = line.is_none() && !*direction_only && !axis_at.is_fixed();
                let off = if line.is_none() && !*direction_only && !onto && base.world.is_some() {
                    let n = self.mitcad_frame(&base.geom)?.normal();
                    self.plane_height(&base.geom)
                        .filter(|_| unit(*axis_dir).is_some_and(|d| dot(d, n).abs() < 1e-9))
                        .map(|h| axis_at.along(n).minus(&h))
                } else {
                    None
                };
                let turns_in_base =
                    in_plane && (!follows || onto || off.as_ref().is_some_and(Linear::is_number));
                let follow_line = |im: &mut Self| -> Result<Value, String> {
                    if follows {
                        im.axis_reference(&axis_at, *axis_dir, component)
                    } else {
                        Ok(json!({"origin": axis_origin, "direction": axis_dir}))
                    }
                };
                if let Some(off) = off.filter(|_| !turns_in_base) {
                    let line = follow_line(self)?;
                    let distance = self.coordinate(&off);
                    let brought = self.add_helper(
                        &json!({"type": "construction_plane", "definition": {"type": "offset",
                            "plane": base.geom, "distance": distance}}),
                        component,
                    )?;
                    let slot = self
                        .params
                        .slot(self.doc, name, angle.as_str(), Kind::Angle)?;
                    let turned = self.add_helper(
                        &json!({"type": "construction_plane", "definition": {"type": "angle",
                            "line": line, "angle": slot, "plane": brought.to_string()}}),
                        component,
                    )?;
                    let back = self.coordinate(&off.times(-1.0));
                    let def = json!({"type": "construction_plane", "definition": {
                        "type": "offset", "plane": turned.to_string(), "distance": back}});
                    let uid = self.add_plane(&def, component, final_name)?;
                    PlaneMade {
                        geom: json!(uid),
                        world,
                        notes,
                    }
                } else if turns_in_base {
                    // An edge or round face of the model (format 39) is the
                    // line where it is found, else where it was picked.
                    let line = match line {
                        Some(g) => self.geo(g, component, &mut notes)?,
                        None => follow_line(self)?,
                    };
                    // MitCad may run the line the other way than the file
                    // turned the plane about it: the turn the other way
                    // round (mitcad#7141).
                    let found: GeomRef =
                        serde_json::from_value(line.clone()).map_err(|e| e.to_string())?;
                    let over = dot(self.doc.resolve_axis(&found)?.direction, *axis_dir) < 0.0;
                    let slot = if over {
                        self.params
                            .slot_of(self.doc, name, angle.as_str(), Kind::Angle, |n| {
                                format!("-{n}")
                            })?
                    } else {
                        self.params
                            .slot(self.doc, name, angle.as_str(), Kind::Angle)?
                    };
                    let def = json!({"type": "construction_plane", "definition": {"type": "angle",
                        "line": line, "angle": slot, "plane": base.geom}});
                    let uid = self.add_plane(&def, component, final_name)?;
                    PlaneMade {
                        geom: json!(uid),
                        world,
                        notes,
                    }
                } else {
                    let w = world.ok_or(
                        "a plane turned about a line outside it, on a plane without a frame",
                    )?;
                    let mut m = self.fixed_plane(&w, component, final_name)?;
                    m.notes.extend(notes);
                    m.notes.push(
                        "a plane turned about a line outside it is fixed where it is now"
                            .to_owned(),
                    );
                    m
                }
            }
            // An origin plane of a component's placement (format 52): the
            // origin plane where it lies in this component now.
            PlaneRef::Datum { datum } => {
                let (item, m) = self.datum_placement(datum, component)?;
                let (_, frame) = origin_frame(&item)
                    .ok_or_else(|| "a plane datum that is not a plane".to_owned())?;
                if is_identity(&m) {
                    // This component's own origin plane.
                    return self.plane_ref(
                        &PlaneRef::Origin { name: item },
                        names,
                        component,
                        final_name,
                    );
                }
                let placed = Frame {
                    o: apply_point(&m, frame.o),
                    x: apply_vector(&m, frame.x),
                    y: apply_vector(&m, frame.y),
                };
                let mut made = self.fixed_plane(&placed, component, final_name)?;
                made.notes.push(
                    "a component's origin plane is fixed where its placement puts it now"
                        .to_owned(),
                );
                made
            }
            PlaneRef::Construction { feature, placement } => {
                let f = self
                    .design
                    .feature(*feature)
                    .ok_or_else(|| format!("no construction plane {feature}"))?;
                // A plane of another component kept where that component
                // stood when it was picked (format 58): MitCad's plane is
                // where the component stands now.
                let author = super::features::CURRENT
                    .with(|c| c.borrow().as_ref().map(|current| current.component));
                if let (Some(placement), Some(author)) = (placement, author)
                    && super::features::moved_since(
                        self.design,
                        &self.poses,
                        author,
                        f.component,
                        placement,
                    )
                {
                    notes.push(
                        "the plane of another component is where that component stands now, where the file keeps it where it stood when it was picked"
                            .to_owned(),
                    );
                }
                let uid = self
                    .made
                    .get(&f.id)
                    .and_then(|m| m.last())
                    .ok_or_else(|| format!("construction plane {} did not come in", f.name))?;
                // A plane of another component (the root's, for a sketch of
                // a component) is linked (mitcad#5088).
                self.datum_elsewhere(uid, self.component_of(f.component), component);
                let world = self.planes.get(&f.id).copied();
                if let Some(n) = final_name {
                    let def = json!({"type": "construction_plane",
                        "definition": {"type": "offset", "plane": uid.to_string(), "distance": 0}});
                    let made = self.add(&def, Some(n), component)?;
                    return Ok(PlaneMade {
                        geom: json!(made.to_string()),
                        world,
                        notes,
                    });
                }
                PlaneMade {
                    geom: json!(uid.to_string()),
                    world,
                    notes,
                }
            }
            PlaneRef::Flipped { base, about_y } => {
                let base = self.plane_ref(base, names, component, final_name)?;
                let world = base.world.map(|w| {
                    if *about_y {
                        Frame {
                            x: scale(w.x, -1.0),
                            ..w
                        }
                    } else {
                        Frame {
                            y: scale(w.y, -1.0),
                            ..w
                        }
                    }
                });
                PlaneMade {
                    geom: base.geom,
                    world,
                    notes: base.notes,
                }
            }
            // The plane of a sketch, its origin in the middle of the
            // sketch's curves (format 85).
            PlaneRef::Sketch { sketch } => {
                let geom = self.sketch_plane_geom(*sketch)?;
                let world = self.sketch_middle(*sketch);
                if final_name.is_some() {
                    let def = json!({"type": "construction_plane",
                        "definition": {"type": "offset", "plane": geom, "distance": 0}});
                    let uid = self.add_plane(&def, component, final_name)?;
                    return Ok(PlaneMade {
                        geom: json!(uid),
                        world,
                        notes,
                    });
                }
                PlaneMade { geom, world, notes }
            }
            PlaneRef::Face {
                plane,
                at,
                name,
                centred,
                ..
            } => {
                let (body, face) = self.face_named(component, None, *at, name.as_deref())?;
                let geom = json!({"body": body.to_string(), "face": face});
                // Its origin the middle of the face as it is now (format
                // 85).
                let plane = &match self.face_middle(&geom) {
                    Some(origin) if *centred => Plane { origin, ..*plane },
                    _ => *plane,
                };
                if let Some(n) = final_name {
                    let def = json!({"type": "construction_plane",
                        "definition": {"type": "offset", "plane": geom, "distance": 0}});
                    let uid = self.add(&def, Some(n), component)?;
                    return Ok(PlaneMade {
                        geom: json!(uid.to_string()),
                        world: Some(Frame::of(plane)),
                        notes,
                    });
                }
                PlaneMade {
                    geom,
                    world: Some(Frame::of(plane)),
                    notes,
                }
            }
            PlaneRef::Midplane { a, b, .. } => {
                let a = self.geo(a, component, &mut notes)?;
                let b = self.geo(b, component, &mut notes)?;
                self.constructed(
                    json!({"type": "midplane", "plane1": a, "plane2": b}),
                    component,
                    final_name,
                    notes,
                )?
            }
            PlaneRef::TwoEdges { a, b } => {
                let a = self.geo(a, component, &mut notes)?;
                let b = self.geo(b, component, &mut notes)?;
                self.constructed(
                    json!({"type": "two_edges", "line1": a, "line2": b}),
                    component,
                    final_name,
                    notes,
                )?
            }
            PlaneRef::ThreePoints { a, b, c } => {
                let a = self.geo(a, component, &mut notes)?;
                let b = self.geo(b, component, &mut notes)?;
                let c = self.geo(c, component, &mut notes)?;
                self.constructed(
                    json!({"type": "three_points", "point1": a, "point2": b, "point3": c}),
                    component,
                    final_name,
                    notes,
                )?
            }
            PlaneRef::Tangent {
                face,
                at,
                reference: None,
                point,
                ..
            } => {
                let face = self.geo(face, component, &mut notes)?;
                // The point it touches at (format 99), else where it was
                // picked.
                let point = match point {
                    Some(p) => self.geo(p, component, &mut notes)?,
                    None => json!({"point": at}),
                };
                self.constructed(
                    json!({"type": "tangent_at_point", "face": face, "point": point}),
                    component,
                    final_name,
                    notes,
                )?
            }
            // Touching where the face turns towards a reference (format 48),
            // on the side of `at`: MitCad's Tangent Plane, which touches
            // where the face turns towards the reference's normal, or half
            // a turn round from there when `at` is on the other side
            // (mitcad#7141).
            PlaneRef::Tangent {
                face,
                at,
                reference: Some(reference),
                angle,
                ..
            } => {
                let turned = match angle {
                    Some(a) => self.params.value(self.doc, a.as_str(), Kind::Angle)?.abs() > 1e-12,
                    None => false,
                };
                if turned {
                    return Err(
                        "a tangent plane turned by an angle from its reference: the file does not say which way round the face"
                            .to_owned(),
                    );
                }
                let fv = self.geo(face, component, &mut notes)?;
                let rv = self.geo(reference, component, &mut notes)?;
                let fg: GeomRef = serde_json::from_value(fv.clone()).map_err(|e| e.to_string())?;
                let rg: GeomRef = serde_json::from_value(rv.clone()).map_err(|e| e.to_string())?;
                let axis = self.doc.resolve_axis(&fg).map_err(|_| {
                    "a tangent plane from a reference on a face without an axis (a ball), where MitCad's turns about one"
                        .to_owned()
                })?;
                let r = self.doc.resolve_plane(&rg)?;
                let side = dot(sub(*at, axis.origin), {
                    let n = cross(r.x_axis, r.y_axis);
                    sub(n, scale(axis.direction, dot(n, axis.direction)))
                });
                let slot = self
                    .params
                    .unnamed(self.doc, if side < 0.0 { "180 deg" } else { "0 deg" });
                self.constructed(
                    json!({"type": "tangent", "face": fv, "angle": slot, "plane": rv}),
                    component,
                    final_name,
                    notes,
                )?
            }
            PlaneRef::AxisPoint { axis, point } => {
                let line = self.geo(axis, component, &mut notes)?;
                let point = self.geo(point, component, &mut notes)?;
                self.constructed(
                    json!({"type": "edge_and_point", "line": line, "point": point}),
                    component,
                    final_name,
                    notes,
                )?
            }
            // Lying along its path (format 80): see `along.rs`.
            PlaneRef::AlongPath {
                path,
                t,
                chain,
                lie_along: true,
            } => {
                let name = names.next();
                return self.lying_along(path, t, name, *chain, component, final_name, notes);
            }
            PlaneRef::AlongPath { path, t, chain, .. } => {
                let name = names.next();
                // With Tangent chain (format 80): the chain's edges or
                // curves in walking order.
                let path = if *chain {
                    self.chain_path_of(path, component, &mut notes)?
                } else {
                    self.path_of(path, component, &mut notes)?
                };
                let slot = self
                    .params
                    .slot(self.doc, name, t.as_str(), Kind::Unitless)?;
                self.constructed(
                    json!({"type": "along_path", "path": path, "distance": slot, "physical": false}),
                    component,
                    final_name,
                    notes,
                )?
            }
            // Through a line, square to a plane: MitCad's Plane at Angle
            // about the line, a quarter turn from the plane (the same plane,
            // its normal the line's direction × the plane's normal), so it
            // follows the plane and the line (mitcad#3969: the plane of a
            // sketch, format 78, follows the sketch). SolidCraft's frame:
            // origin on the line, x along it.
            PlaneRef::Perpendicular { plane, line } => {
                let pv = self.geo(plane, component, &mut notes)?;
                let lv = self.geo(line, component, &mut notes)?;
                let pg: GeomRef = serde_json::from_value(pv.clone()).map_err(|e| e.to_string())?;
                let lg: GeomRef = serde_json::from_value(lv.clone()).map_err(|e| e.to_string())?;
                let p = self.doc.resolve_plane(&pg)?;
                let l = self.doc.resolve_axis(&lg)?;
                let n = cross(p.x_axis, p.y_axis);
                let normal =
                    unit(cross(l.direction, n)).ok_or("the line is square to the plane")?;
                let x = unit(l.direction).ok_or("the line has no direction")?;
                let frame = Frame {
                    o: l.origin,
                    x,
                    y: cross(normal, x),
                };
                let quarter = self.params.unnamed(self.doc, "90 deg");
                let def = json!({"type": "construction_plane", "definition": {"type": "angle",
                    "line": lv, "angle": quarter, "plane": pv}});
                let uid = self.add_plane(&def, component, final_name)?;
                PlaneMade {
                    geom: json!(uid),
                    world: Some(frame),
                    notes,
                }
            }
            // Through a point, square to a line (format 64): a straight
            // edge or sketch line is MitCad's plane normal to it where it
            // is nearest the point, moved through the point (on a line
            // ended short of the point, too); an origin axis is the origin
            // plane square to it moved through the point.
            PlaneRef::SquareToLine { line, point } => {
                let at = self.geo(point, component, &mut notes)?;
                // A construction axis, a round face's axis or a round
                // edge's (mitcad#3981): MitCad's Plane Normal to Line
                // through the point, which follows the axis.
                let round_edge = matches!(line.as_ref(), GeoRef::Edge { .. })
                    && !self.is_straight(line, component)?;
                if round_edge || matches!(line.as_ref(), GeoRef::Axis { .. } | GeoRef::Face { .. })
                {
                    let lv = self.geo(line, component, &mut notes)?;
                    return self.constructed(
                        json!({"type": "normal_to_line", "line": lv, "point": at}),
                        component,
                        final_name,
                        notes,
                    );
                }
                let base = match line.as_ref() {
                    GeoRef::Edge { .. } | GeoRef::SketchCurve { .. } => {
                        self.straight(line, component)?;
                        let path = self.path_of(line, component, &mut notes)?;
                        let helper = self.add_helper(
                            &json!({"type": "construction_plane", "definition": {
                                "type": "normal_at_point", "path": path, "point": at}}),
                            component,
                        )?;
                        json!(helper.to_string())
                    }
                    GeoRef::World { axis } => json!(square_to_axis(axis)?),
                    GeoRef::Datum { datum } => {
                        let (item, m) = self.datum_placement(datum, component)?;
                        if !is_identity(&m) {
                            notes.push(
                                "a component's origin datum is fixed where its placement puts it now"
                                    .to_owned(),
                            );
                            let d = match item.as_str() {
                                "X" => [1.0, 0.0, 0.0],
                                "Y" => [0.0, 1.0, 0.0],
                                "Z" => [0.0, 0.0, 1.0],
                                _ => {
                                    return Err(
                                        "a component's origin datum that is not an axis".to_owned()
                                    );
                                }
                            };
                            json!({"origin": apply_point(&m, [0.0; 3]), "normal": apply_vector(&m, d)})
                        } else {
                            json!(square_to_axis(&item)?)
                        }
                    }
                    _ => {
                        return Err(
                            "a plane square to a reference that is no line or axis, which this import does not resolve"
                                .to_owned(),
                        );
                    }
                };
                self.constructed(
                    json!({"type": "offset_through_point", "plane": base, "point": at}),
                    component,
                    final_name,
                    notes,
                )?
            }
        };
        Ok(made)
    }

    /// How far a plane lies from the component's origin along its normal,
    /// as a sum that follows its offsets: an origin plane, a fixed plane,
    /// and offsets of them. None for a plane found on the model.
    fn plane_height(&self, geom: &Value) -> Option<Linear> {
        match geom.as_str()? {
            "xy" | "xz" | "yz" => Some(Linear::number(0.0)),
            uid => self.plane_heights.get(uid).cloned(),
        }
    }

    /// A construction plane of a MitCad definition, with MitCad's frame.
    pub(super) fn constructed(
        &mut self,
        definition: Value,
        component: ComponentUid,
        final_name: Option<&str>,
        notes: Vec<String>,
    ) -> Result<PlaneMade, String> {
        let def = json!({"type": "construction_plane", "definition": definition});
        let uid = self.add_plane(&def, component, final_name)?;
        let world = self
            .doc
            .datum(uid.parse().map_err(|_| "a feature id")?)
            .and_then(|d| match d {
                Datum::Plane(p) => Some(Frame {
                    o: p.origin,
                    x: p.x_axis,
                    y: p.y_axis,
                }),
                _ => None,
            });
        let mut notes = notes;
        if final_name.is_none() {
            notes.push("the frame of the plane is MitCad's".to_owned());
        }
        Ok(PlaneMade {
            geom: json!(uid),
            world: if final_name.is_some() { world } else { None },
            notes,
        })
    }

    /// A fixed plane (`fixed` construction plane).
    fn fixed_plane(
        &mut self,
        frame: &Frame,
        component: ComponentUid,
        final_name: Option<&str>,
    ) -> Result<PlaneMade, String> {
        let def = json!({"type": "construction_plane",
            "definition": {"type": "fixed", "origin": frame.o, "x_axis": frame.x, "y_axis": frame.y}});
        let uid = self.add_plane(&def, component, final_name)?;
        self.plane_heights
            .insert(uid.clone(), Linear::number(dot(frame.o, frame.normal())));
        Ok(PlaneMade {
            geom: json!(uid),
            world: Some(*frame),
            notes: Vec::new(),
        })
    }

    /// Adds a construction plane: the feature of the file (named) or a
    /// hidden helper. Its id as a plane reference.
    pub(super) fn add_plane(
        &mut self,
        def: &Value,
        component: ComponentUid,
        final_name: Option<&str>,
    ) -> Result<String, String> {
        let uid = match final_name {
            Some(n) => self.add(def, Some(n), component)?,
            None => self.add_helper(def, component)?,
        };
        Ok(uid.to_string())
    }

    /// A plane for a feature (a mirror's, a split's): a fixed plane where
    /// the file's plane is fixed, else as for a sketch.
    pub(super) fn feature_plane(
        &mut self,
        f: &Feature,
        p: &PlaneRef,
        pointer: &str,
        component: ComponentUid,
        notes: &mut Vec<String>,
    ) -> Result<Value, String> {
        if let PlaneRef::Custom { plane } = p {
            let w = Frame::of(plane);
            return Ok(json!({"origin": w.o, "normal": w.normal(), "x_axis": w.x}));
        }
        let names = self.input_names(f, pointer);
        let mut it = names.iter().map(String::as_str);
        let made = self.plane_ref(p, &mut it, component, None)?;
        notes.extend(made.notes);
        Ok(made.geom)
    }

    /// The parameter names of the inputs under a JSON pointer of a feature
    /// (its plane's offsets and angles), in walk order.
    pub(super) fn input_names(&self, f: &Feature, pointer: &str) -> Vec<String> {
        mitcad_solidcraft::inputs::inputs(&f.def)
            .into_iter()
            .zip(f.param_names.iter())
            .filter(|(i, _)| i.pointer.starts_with(pointer))
            .map(|(_, n)| n.clone())
            .collect()
    }

    /// A construction reference as a MitCad reference.
    pub(super) fn geo(
        &mut self,
        g: &GeoRef,
        component: ComponentUid,
        notes: &mut Vec<String>,
    ) -> Result<Value, String> {
        Ok(match g {
            GeoRef::Point { p } => json!({"point": p}),
            GeoRef::Origin => json!("origin"),
            GeoRef::Vertex { at, .. } => match self.vertex_at(component, *at) {
                Ok((body, vertex)) => json!({"body": body.to_string(), "vertex": vertex}),
                Err(_) => {
                    notes.push(format!("the vertex at {at:?} is a fixed point"));
                    json!({"point": at})
                }
            },
            GeoRef::Edge { at, name } => {
                let (body, edge) = self.edge_named(component, None, *at, name.as_deref())?;
                json!({"body": body.to_string(), "edge": edge})
            }
            GeoRef::Face { at, name, body } => {
                let on = body.as_deref().filter(|b| self.bodies.contains_key(*b));
                let (body, face) = self.face_named(component, on, *at, name.as_deref())?;
                json!({"body": body.to_string(), "face": face})
            }
            // An edge on one placement of its component (format 85): found
            // where that placement shows it.
            GeoRef::PlacedEdge {
                body,
                path,
                at,
                name,
                ..
            } => {
                let at = self.seen_from(path, *at, component)?;
                let own = self
                    .bodies
                    .get(body)
                    .and_then(|b| self.doc.body_component(*b))
                    == Some(component);
                let on = own.then_some(body.as_str());
                let (body, edge) = self.edge_named(component, on, at, Some(name))?;
                json!({"body": body.to_string(), "edge": edge})
            }
            GeoRef::Plane { plane } => {
                let made = self.plane_ref(plane, &mut std::iter::empty(), component, None)?;
                notes.extend(made.notes);
                made.geom
            }
            GeoRef::World { axis } => json!(axis.to_ascii_lowercase()),
            GeoRef::Axis { feature } | GeoRef::ConstructPoint { feature } => {
                let f = self
                    .design
                    .feature(*feature)
                    .ok_or("the construction axis or point it uses is not in the design")?;
                let uid = self
                    .made
                    .get(&f.id)
                    .and_then(|m| m.last())
                    .ok_or_else(|| format!("{} did not come in", f.name))?;
                self.datum_elsewhere(uid, self.component_of(f.component), component);
                json!(uid.to_string())
            }
            // A 3D curve's node (`w3:1`, format 52) and a 3D curve are
            // the 3D sketch's (mitcad#2157).
            GeoRef::SketchPoint { sketch, point } => self
                .sketches
                .get(sketch)
                .ok_or("the sketch did not come in")?
                .point_ref(point)?,
            GeoRef::SketchCurve { sketch, curve } => self
                .sketches
                .get(sketch)
                .ok_or("the sketch did not come in")?
                .curve_ref(curve)?,
            // The plane a sketch lies on (format 78): the plane the MitCad
            // sketch lies on, found again on each recompute.
            GeoRef::SketchPlane { sketch } => self.sketch_plane_geom(*sketch)?,
            // An origin datum of a component's placement (format 52): this
            // component's own where the placement is its own, else fixed
            // where the placement puts it now.
            GeoRef::Datum { datum } => {
                let (item, m) = self.datum_placement(datum, component)?;
                let own = is_identity(&m);
                if !own {
                    notes.push(
                        "a component's origin datum is fixed where its placement puts it now"
                            .to_owned(),
                    );
                }
                match item.as_str() {
                    "O" if own => json!("origin"),
                    "O" => json!({"point": apply_point(&m, [0.0; 3])}),
                    "X" | "Y" | "Z" => {
                        let d = match item.as_str() {
                            "X" => [1.0, 0.0, 0.0],
                            "Y" => [0.0, 1.0, 0.0],
                            _ => [0.0, 0.0, 1.0],
                        };
                        if own {
                            json!(item.to_ascii_lowercase())
                        } else {
                            json!({"origin": apply_point(&m, [0.0; 3]), "direction": apply_vector(&m, d)})
                        }
                    }
                    _ => {
                        let plane = PlaneRef::Datum {
                            datum: datum.clone(),
                        };
                        let made =
                            self.plane_ref(&plane, &mut std::iter::empty(), component, None)?;
                        made.geom
                    }
                }
            }
            // A snap point (format 55): the edge MitCad resolves to the
            // centre or middle, or the sketch's centre point, else fixed
            // where it is now ([`super::snaps`], mitcad#3967).
            GeoRef::Snap { of, kind, at, .. } => self.snap(of, kind, *at, component, notes)?,
        })
    }

    /// A point of the component the placement `path` (occurrence ids, root
    /// first) ends at, as `component` sees it now.
    fn seen_from(&self, path: &[u64], p: Vec3, component: ComponentUid) -> Result<Vec3, String> {
        let ids: Vec<String> = path.iter().map(ToString::to_string).collect();
        if ids.is_empty() {
            return Ok(p);
        }
        let key = format!("o:{}/origin/O", ids.join("/"));
        let (_, m) = self.datum_placement(&key, component)?;
        Ok(apply_point(&m, p))
    }

    /// The frame of a sketch with its origin in the middle of the box round
    /// the sketch's curves (its own origin without curves).
    fn sketch_middle(&self, sketch: u64) -> Option<Frame> {
        let made = self.sketches.get(&sketch)?;
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        if let Some(output) = self.doc.sketch_output(made.uid) {
            for curve in output.solved.curves.values() {
                let (a, b) = curve.bounds();
                for i in 0..2 {
                    lo[i] = lo[i].min(a[i]);
                    hi[i] = hi[i].max(b[i]);
                }
            }
        }
        if lo[0] > hi[0] {
            return Some(made.frame);
        }
        let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        Some(Frame {
            o: made.frame.point(middle),
            ..made.frame
        })
    }

    /// The item of an origin datum's key (`o:2/3/origin/XY`) and the
    /// placement of its component in `component`'s coordinates now: the
    /// occurrences of its path, root first, then back through `component`'s
    /// own placement.
    fn datum_placement(&self, key: &str, component: ComponentUid) -> Result<(String, Mat), String> {
        let (path, item) = mitcad_solidcraft::kinds::datum_key(key)
            .ok_or_else(|| "a component's origin datum that is not one".to_owned())?;
        let mut placed = mitcad_solidcraft::document::IDENTITY;
        for id in &path {
            let o = self
                .design
                .occurrences
                .iter()
                .find(|o| o.id == *id)
                .ok_or("a component's origin datum on a placement the file does not have")?;
            placed = mat_mul(&placed, &self.poses.placement(o));
        }
        let own = self
            .components
            .iter()
            .find(|(_, uid)| **uid == component)
            .map_or(0, |(id, _)| *id);
        let world = self.poses.world(self.design, own);
        Ok((item, mat_mul(&rigid_inverse(&world), &placed)))
    }

    /// A path (an edge or a sketch curve) as a MitCad path reference.
    pub(super) fn path_of(
        &mut self,
        g: &GeoRef,
        component: ComponentUid,
        _notes: &mut Vec<String>,
    ) -> Result<Value, String> {
        Ok(match g {
            GeoRef::Edge { at, .. } => {
                let (body, edge) = self.edge_at(component, None, *at)?;
                json!({"body": body.to_string(), "edges": [edge]})
            }
            GeoRef::SketchCurve { sketch, curve } => {
                let s = self
                    .sketches
                    .get(sketch)
                    .ok_or("the sketch did not come in")?;
                // A 3D curve: the typed path of the 3D sketch (mitcad#2157).
                match &s.spatial {
                    Some(sp) if sp.wire(curve).is_some() => sp.path(std::slice::from_ref(curve))?,
                    _ => json!({"sketch": s.uid.to_string(), "curve": s.curve(curve)?}),
                }
            }
            other => return Err(format!("{other:?} is not a path")),
        })
    }
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// Whether the line of a plane square to it (format 64) is straight: a
    /// sketch line, or an edge whose curve is a line. SolidCraft takes a
    /// round edge's axis there, which MitCad's plane normal to a path does
    /// not.
    fn straight(&self, g: &GeoRef, component: ComponentUid) -> Result<(), String> {
        if self.is_straight(g, component)? {
            Ok(())
        } else {
            Err(
                "a plane square to a curve that is not a straight line, which this import does not resolve"
                    .to_owned(),
            )
        }
    }

    /// Whether `g` is a sketch line or an edge whose curve is a line; an
    /// edge that is not found is an error.
    fn is_straight(&self, g: &GeoRef, component: ComponentUid) -> Result<bool, String> {
        Ok(match g {
            GeoRef::SketchCurve { sketch, curve } => self
                .sketches
                .get(sketch)
                .ok_or("the sketch did not come in")?
                .sketch
                .curves
                .iter()
                .find(|c| &c.id == curve)
                .is_some_and(|c| {
                    matches!(c.kind, mitcad_solidcraft::sketch::CurveKind::Line { .. })
                }),
            GeoRef::Edge { at, .. } => {
                let (body, edge) = self.edge_at(component, None, *at)?;
                let shape = self
                    .doc
                    .body_shape(body)
                    .ok_or("the body of the line is gone")?;
                let parsed: mitcad_model::EdgeName =
                    edge.parse().map_err(|_| format!("edge {edge}"))?;
                matches!(
                    self.doc.kernel().edge_geometry(shape, &parsed),
                    Ok(mitcad_model::datum::CurveGeometry::Line { .. })
                )
            }
            _ => false,
        })
    }
}

/// The origin plane square to an origin axis.
fn square_to_axis(axis: &str) -> Result<&'static str, String> {
    match axis.to_ascii_uppercase().as_str() {
        "X" => Ok("yz"),
        "Y" => Ok("xz"),
        "Z" => Ok("xy"),
        _ => Err("an origin axis that is not one".to_owned()),
    }
}

/// `w` brought onto the line through `at` along `dir` (SolidCraft's
/// `plane_onto_line`, format 74): tilted by the least turn that makes it
/// parallel to the line, then moved along its normal until it holds the
/// line; None for a line within 1e-6 of square to it.
pub(crate) fn onto_line(w: &Frame, at: Vec3, dir: Vec3) -> Option<Frame> {
    let d = unit(dir)?;
    let n = w.normal();
    let along = sub(n, scale(d, dot(d, n)));
    if norm(along) <= 1e-6 {
        return None;
    }
    let to = unit(along)?;
    let k = cross(n, to);
    let (sin, cos) = (norm(k), dot(n, to));
    let (x, y) = match unit(k) {
        Some(k) if sin > 1e-12 => {
            let tilt = |v: Vec3| {
                add(
                    add(scale(v, cos), scale(cross(k, v), sin)),
                    scale(k, dot(k, v) * (1.0 - cos)),
                )
            };
            (tilt(w.x), tilt(w.y))
        }
        _ => (w.x, w.y),
    };
    Some(Frame {
        o: sub(w.o, scale(to, dot(to, sub(w.o, at)))),
        x,
        y,
    })
}

/// Whether a placement moves nothing (within 1e-9).
pub(crate) fn is_identity(m: &Mat) -> bool {
    m.iter()
        .flatten()
        .zip(mitcad_solidcraft::document::IDENTITY.iter().flatten())
        .all(|(a, b)| (a - b).abs() < 1e-9)
}

/// The inverse of a rigid placement (a turn and a move): the turn's
/// transpose, and the move back through it.
pub(crate) fn rigid_inverse(m: &Mat) -> Mat {
    let mut out = mitcad_solidcraft::document::IDENTITY;
    for (c, col) in out.iter_mut().enumerate().take(3) {
        for (r, cell) in col.iter_mut().enumerate().take(3) {
            *cell = m[r][c];
        }
    }
    let t = apply_vector(&out, [m[3][0], m[3][1], m[3][2]]);
    out[3] = [-t[0], -t[1], -t[2], 1.0];
    out
}
