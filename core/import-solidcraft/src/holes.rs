// SPDX-License-Identifier: MIT
//! Holes: SolidCraft's `hole` as MitCad's.
//!
//! - **Where it starts.** On its face (a position off every face moves along
//!   the drill onto the one it enters, [`super::hole_entry`]), on the points
//!   of a sketch, at distances from edges; in the air at its position
//!   (`from_position`,
//!   format 78); and, where the drill is not square to the face or the
//!   depths are measured from the position instead of the face
//!   (`measure_from`, format 77), at a point of its own: MitCad's hole
//!   then starts so much earlier, square to the drill, that all of its
//!   rim lies outside the face, and its depths are that much longer.
//! - **A pocket for the head** above a countersink (`head_clearance`,
//!   format 78) is MitCad's counterdrill.
//! - **Threads.** A modelled tapped thread is the hole's own thread, a
//!   cosmetic one a cosmetic thread on the drilled walls, so the hole
//!   keeps the file's diameter.
//!
//! What changes nothing here: the bolt a clearance hole was made for
//! (`clearance`), the drill the thread sized (`auto_thread_diameter`,
//! `saved_drill_for`: `diameter` is what is drilled), the frame of a free
//! position (`position_in_component`, which only keeps a start inside a body
//! where it is), and how the faces of a modelled
//! thread are laid out (`half_turn_flanks`, `drilled_then_sized`).

use mitcad_model::features::thread_table::check_class;
use mitcad_model::{BodyUid, ComponentUid, FaceName, Kernel};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::inputs::Kind;
use mitcad_solidcraft::kinds as k;
use serde_json::{Value, json};

use super::hole_entry::{Entry, entry};
use super::later_formats as later;
use super::positions::Position;
use super::threads;
use super::{Importer, MapResult, Mapped, NotMapped};
use mitcad_import_base::geom::{dot, scale, sub, unit};

/// Closer to square than this, the drill is square to its face (the sine
/// of the angle).
const SQUARE: f64 = 1e-7;

/// Where a hole starts.
struct Start {
    placement: Value,
    flip: bool,
    /// The way it drills.
    into: [f64; 3],
    /// How much earlier than the file's depths count MitCad's hole starts,
    /// as formulas: added to its depth and its counterbore's.
    earlier: Vec<String>,
    /// How much earlier than the face it enters: a countersink's cone
    /// starts that far down.
    above: Vec<String>,
}

impl Start {
    fn on(placement: Value, into: [f64; 3]) -> Self {
        Start {
            placement,
            flip: false,
            into,
            earlier: Vec::new(),
            above: Vec::new(),
        }
    }
}

/// `at` with the plane square to the drill through its point.
fn square_at(point: Value, into: [f64; 3]) -> Value {
    json!({"type": "at", "at": {"point": point,
        "plane": {"origin": [0.0, 0.0, 0.0], "normal": into.map(|v| -v)}}})
}

/// The start of a hole at sketch points.
fn at_points<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    h: &k::Hole,
    points: &k::SketchPoints,
    notes: &mut Vec<String>,
) -> Result<Start, NotMapped> {
    let s = im
        .sketches
        .get(&points.sketch)
        .cloned()
        .ok_or("the sketch did not come in")?;
    let ids: Vec<String> = points
        .ids
        .iter()
        .map(|p| s.point(p))
        .collect::<Result<_, _>>()?;
    // A design before format 53 moves a point inside a body back to the
    // body's surface; MitCad drills from the sketch's plane, as the file
    // does since. Only a sketch on a derived plane can lie inside a body
    // that way.
    let derived = im
        .design
        .feature(points.sketch)
        .and_then(|sk| sk.def.pointer("/plane/type"))
        .and_then(Value::as_str)
        .is_some_and(|t| !matches!(t, "origin" | "face" | "custom"));
    if h.old_surface_start && derived && !points.single {
        notes.push(
            "its holes start at the sketch's plane, where the file moves a point inside a body back to the body's surface"
                .to_owned(),
        );
    }
    // Against the sketch's normal, or along it when turned over.
    let into = scale(s.frame.normal(), if points.flip { 1.0 } else { -1.0 });
    let mut start = Start::on(
        json!({"type": "sketch_points", "sketch": s.uid.to_string(), "points": ids}),
        into,
    );
    start.flip = points.flip;
    Ok(start)
}

/// The start of a hole at its own position.
fn at_position<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    h: &k::Hole,
    into: [f64; 3],
    component: ComponentUid,
    notes: &mut Vec<String>,
) -> Result<Start, NotMapped> {
    let position = match &h.at {
        Some(at) => im.position(at)?,
        None => Position::fixed(h.position),
    };
    if h.from_position {
        // In the air, or in a void: it starts right there.
        let point = im.point_reference(&position, component)?;
        return Ok(Start::on(square_at(point, into), into));
    }
    if !h.references.is_empty() {
        // Format 35: at its distances from edges of its face, where the
        // edges are now (mitcad#7141).
        let at = im.at_edges(f, &h.references, &position, into, component)?;
        return Ok(Start::on(json!({"type": "at", "at": at}), into));
    }
    let named = im.face_named(
        component,
        None,
        position.now,
        f.face_names.first().map(String::as_str),
    );
    // Off every face: where the drill enters the material.
    let (body, face, entered) = match named {
        Ok((body, face)) => (body, face, None),
        Err(no_face) => match entry(im, f, component, position.now, into) {
            Some(Entry::Face { body, face, at }) => (body, face, Some(at)),
            Some(Entry::Here) => {
                let point = im.point_reference(&position, component)?;
                return Ok(Start::on(square_at(point, into), into));
            }
            None => return Err(no_face.into()),
        },
    };
    let on = json!({"body": body.to_string(), "face": face});
    let measured = h.measure_from.as_deref() == Some("position");
    let Ok(frame) = im.mitcad_frame(&on) else {
        // A round face: MitCad drills along its radius.
        if measured {
            return Err(NotMapped::Unmapped(
                "its depth is measured from a point off a round face, where MitCad measures it from the face"
                    .to_owned(),
            ));
        }
        if let Some(at) = entered {
            if !position.is_fixed() {
                notes.push(
                    "its start stays where it is now: its point lies off the round face it drills into"
                        .to_owned(),
                );
            }
            return Ok(Start::on(square_at(json!({"point": at}), into), into));
        }
        if !position.is_fixed() {
            if let Some(into) = on_round_face(im, body, &face, &position, into, h.mirror_outward) {
                let point = im.point_reference(&position, component)?;
                return Ok(Start::on(square_at(point, into), into));
            }
            notes.push(
                "its point stays where it is now: it does not lie on the round face it drills into"
                    .to_owned(),
            );
        }
        return Ok(Start::on(
            json!({"type": "face", "body": body.to_string(), "face": face,
                "points": [position.now]}),
            into,
        ));
    };
    let normal = frame.normal();
    let mut into = into;
    let mut against = dot(normal, into);
    if against > SQUARE && h.mirror_outward {
        // Designs before format 78 mirror a direction that leaves the face
        // into it.
        into = sub(into, scale(normal, 2.0 * against));
        against = -against;
    }
    // From the position to the face along the drill.
    let to_face = if against.abs() > SQUARE {
        dot(sub(frame.o, position.now), normal) / against
    } else {
        return Err("its direction runs along the face it starts on".into());
    };
    let shift = if measured && to_face.abs() > 1e-6 {
        to_face
    } else {
        0.0
    };
    let square = 1.0 + against < SQUARE * SQUARE;
    if square && shift == 0.0 {
        let placement = if position.is_fixed() {
            json!({"type": "face", "body": body.to_string(), "face": face,
                "points": [position.now]})
        } else {
            // A point that follows its parameters: where the line along the
            // drill through it meets the face, as the file starts the hole
            // on the surface.
            let point = im.dropped_onto(&position, into, &on, component)?;
            json!({"type": "at", "at": {"point": point, "plane": on}})
        };
        return Ok(Start::on(placement, into));
    }
    let mut start;
    if shift > 0.0 {
        // Above the face: it starts at the position, its countersink at the
        // face below.
        let point = im.point_reference(&position, component)?;
        start = Start::on(square_at(point, into), into);
        start.above.push(format!("{shift} mm"));
    } else {
        // On the face, below which the position may lie.
        let point = if position.is_fixed() {
            let p: [f64; 3] = std::array::from_fn(|i| position.now[i] + into[i] * to_face);
            json!({"point": p})
        } else {
            im.dropped_onto(&position, into, &on, component)?
        };
        start = Start::on(square_at(point, into), into);
        if shift < 0.0 {
            start.earlier.push(format!("{} mm", -shift));
        }
    }
    if shift != 0.0 && !position.is_fixed() {
        notes.push(
            "the distance between its position and the face it enters is as it is now".to_owned(),
        );
    }
    if !square && against < 0.0 {
        // The rim's high side: the widest radius times the slope.
        let slope = (1.0 - against * against).max(0.0).sqrt() / -against;
        let widest = match &h.hole {
            k::HoleKind::Counterbore { .. } => im.term(f, "/hole/cb_diameter")?,
            k::HoleKind::Countersink { .. } => im.term(f, "/hole/cs_diameter")?,
            _ => im.term(f, "/diameter")?,
        };
        let rise = format!("{widest} * {}", slope / 2.0);
        start.placement["at"]["offset"] = json!(im.params.unnamed(im.doc, &rise));
        start.earlier.push(rise.clone());
        start.above.push(rise);
    }
    Ok(start)
}

/// The way a hole drills into a round face at `position`, where the point
/// lies on the face: the file's direction, mirrored into the material for a
/// design that does so (`mirror`). None where the point lies off the face:
/// the file then starts the hole where the drill meets it.
fn on_round_face<K: Kernel>(
    im: &Importer<'_, '_, K>,
    body: BodyUid,
    face: &str,
    position: &Position,
    into: [f64; 3],
    mirror: bool,
) -> Option<[f64; 3]> {
    let name: FaceName = face.parse().ok()?;
    let cylinder = im
        .doc
        .kernel()
        .face_cylinder(im.doc.body_shape(body)?, &name)
        .ok()?;
    let from = sub(position.now, cylinder.axis.origin);
    let axis = cylinder.axis.direction;
    let radial = sub(from, scale(axis, dot(from, axis)));
    let out = unit(radial)?;
    if (dot(radial, out) - cylinder.radius).abs() > 1e-6 {
        return None;
    }
    let inward = if cylinder.internal {
        out
    } else {
        scale(out, -1.0)
    };
    let along = dot(inward, into);
    Some(if along < 0.0 && mirror {
        sub(into, scale(inward, 2.0 * along))
    } else {
        into
    })
}

/// The hole's drill point, or its flat bottom.
fn drill_point<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    def: &mut Value,
    pointed: bool,
) -> Result<(), String> {
    if pointed {
        def["tip_angle"] = json!(im.slot(f, "/hole/tip_angle")?);
    } else {
        def["flat"] = json!(true);
    }
    Ok(())
}

/// `n` with the formulas of `more` added.
fn plus(n: &str, more: &[String]) -> String {
    more.iter()
        .fold(n.to_owned(), |sum, m| format!("{sum} + {m}"))
}

/// Where a hole runs to.
enum Extent {
    Object(Value),
    Depth,
    ThroughAll,
}

pub(super) fn hole<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let h: k::Hole = f.typed()?;
    let mut notes = Vec::new();
    if later::has(f, "/far") {
        return Err(NotMapped::Unmapped(
            "it has a countersink or a counterbore on its far side as well, where MitCad's hole has one at its start"
                .to_owned(),
        ));
    }
    if later::has(f, "/hardware") {
        notes.push(
            "the hole for its press-in hardware comes in without the hardware's name".to_owned(),
        );
    }
    // Into the material; holes at sketch points take the sketch's normal.
    let into = match (im.direction(&h.direction), &h.points) {
        (Ok(d), _) => d.now,
        (Err(_), Some(_)) => [0.0, 0.0, -1.0],
        (Err(e), None) => return Err(e.into()),
    };
    // What needs hidden points and planes comes first: the hole's own
    // values are made with the hole.
    let object = im.object_ref(f, "/to_ref", component)?;
    let start = match &h.points {
        Some(points) => at_points(im, &h, points, &mut notes)?,
        None => at_position(im, f, &h, into, component, &mut notes)?,
    };
    let extent = match (object, h.to) {
        (Some(object), _) => Extent::Object(object),
        (None, Some(to)) => Extent::Object(
            im.object_at(
                component,
                to,
                start.into,
                f.face_names
                    .get(usize::from(h.points.is_none()))
                    .map(String::as_str),
            ),
        ),
        (None, None) if h.depth.is_some() => Extent::Depth,
        (None, None) => Extent::ThroughAll,
    };
    // The numbers a thread is measured by now.
    let diameter_now = im.value_at(f, "/diameter", Kind::Length)?;
    let bore_now = match extent {
        Extent::Depth => Some(im.value_at(f, "/depth", Kind::Length)?),
        _ => None,
    };
    let left = h.hand.as_deref() == Some("left");
    let tapped = Tapped::of(im, f, &h, left, &start, bore_now, &mut notes)?;
    let extent = match extent {
        Extent::Object(object) => json!({"type": "to_object", "object": object}),
        Extent::Depth if start.earlier.is_empty() => {
            json!({"type": "distance", "depth": im.slot(f, "/depth")?})
        }
        Extent::Depth => {
            let depth = im.slot_of(f, "/depth", |n| plus(n, &start.earlier))?;
            json!({"type": "distance", "depth": depth})
        }
        Extent::ThroughAll => json!({"type": "through_all"}),
    };
    let diameter = im.slot(f, "/diameter")?;
    let mut def = json!({"type": "hole", "placement": start.placement, "diameter": diameter,
        "extent": extent, "flip": start.flip});
    match &h.hole {
        k::HoleKind::Simple => def["flat"] = json!(true),
        k::HoleKind::Drilled { .. } => drill_point(im, f, &mut def, true)?,
        k::HoleKind::Counterbore {
            tip_angle, bridge, ..
        } => {
            let depth = if start.earlier.is_empty() {
                im.slot(f, "/hole/cb_depth")?
            } else {
                im.slot_of(f, "/hole/cb_depth", |n| plus(n, &start.earlier))?
            };
            def["kind"] = json!({"type": "counterbore",
                "diameter": im.slot(f, "/hole/cb_diameter")?, "depth": depth});
            // A drill point below the bore (format 36), else flat.
            drill_point(im, f, &mut def, tip_angle.is_some())?;
            // Printing bridge layers below the counterbore's floor (format
            // 51): MitCad's stepped bridging, a slot as wide as the hole
            // and then its square.
            if bridge.is_some() {
                def["print_bridging"] = json!("stepped");
                notes.push(
                    "its bridge layers are MitCad's print bridging: as thick as the print's layers, and only where the counterbore opens toward the print bed"
                        .to_owned(),
                );
            }
        }
        k::HoleKind::Countersink { tip_angle, .. } => {
            // A pocket for the head above the cone (format 78), and what
            // the hole starts above its face.
            let head = f
                .def
                .pointer("/hole/head_clearance")
                .is_some_and(|v| !v.is_null())
                && im.value_at(f, "/hole/head_clearance", Kind::Length)? > 1e-9;
            let pocket = match (head, start.above.is_empty()) {
                (false, true) => None,
                (true, true) => Some(im.slot(f, "/hole/head_clearance")?),
                (true, false) => {
                    Some(im.slot_of(f, "/hole/head_clearance", |n| plus(n, &start.above))?)
                }
                (false, false) => {
                    let above = start.above.join(" + ");
                    Some(im.params.unnamed(im.doc, &above))
                }
            };
            let cone = im.slot(f, "/hole/cs_diameter")?;
            let angle = im.slot(f, "/hole/cs_angle")?;
            def["kind"] = match pocket {
                Some(depth) => json!({"type": "counterdrill", "diameter": cone, "depth": depth,
                    "angle": angle}),
                None => json!({"type": "countersink", "diameter": cone, "angle": angle}),
            };
            drill_point(im, f, &mut def, tip_angle.is_some())?;
        }
    }
    let mut cosmetic = None;
    match tapped {
        Tapped::Modelled(thread) => def["thread"] = thread.definition(im, f)?,
        Tapped::Cosmetic { thread, length } => cosmetic = Some((thread, length)),
        Tapped::None => {}
    }
    let hole = im.add(&def, Some(&f.name), component)?;
    if let Some((thread, length)) = cosmetic {
        let made = match thread {
            Some(thread) => im.thread_on_walls(
                f,
                hole,
                (diameter_now, start.into),
                &thread,
                length.as_deref(),
                component,
            ),
            None => Err("no such size".to_owned()),
        };
        if made.is_err() {
            im.params.forget_pending();
            let mut what = format!("a cosmetic thread {}", h.thread.as_deref().unwrap_or(""));
            if left {
                what.push_str(" (left-hand)");
            }
            if h.thread_depth.is_some() {
                what.push_str(" over part of the wall");
            }
            notes.push(format!("{what} is a note: the hole keeps its diameter"));
        }
    }
    Ok(Mapped::partial(notes))
}

/// A hole's thread.
enum Tapped {
    None,
    /// Cut into the wall (format 49).
    Modelled(Box<Modelled>),
    /// Only listed: MitCad's thread on the walls, none when its size is not
    /// one of MitCad's, and its length, a formula.
    Cosmetic {
        thread: Option<Value>,
        length: Option<String>,
    },
}

/// A modelled tapped thread before its values are made.
struct Modelled {
    thread: Value,
    size: threads::Size,
    /// Where the wall starts below the hole's start, a formula.
    offset: Option<String>,
    depth: bool,
    fade: Option<Option<threads::Fade>>,
}

impl Tapped {
    fn of<K: Kernel>(
        im: &mut Importer<'_, '_, K>,
        f: &Feature,
        h: &k::Hole,
        left: bool,
        start: &Start,
        bore_now: Option<f64>,
        notes: &mut Vec<String>,
    ) -> Result<Tapped, NotMapped> {
        let Some(designation) = &h.thread else {
            return Ok(Tapped::None);
        };
        let size = match threads::size(None, designation) {
            Ok(size) => size,
            Err(_) if !h.modeled => {
                return Ok(Tapped::Cosmetic {
                    thread: None,
                    length: None,
                });
            }
            Err(e) => return Err(e),
        };
        let mut thread = size.thread.clone();
        if left {
            thread["right_handed"] = json!(false);
        }
        if let Some(class) = &h.thread_class {
            // A drawing's callout, which changes no geometry.
            if check_class(size.standard, class, Some(true)).is_ok() {
                thread["class"] = json!(class);
            }
        }
        if !h.modeled {
            let length = match &h.thread_depth {
                Some(_) => Some(im.term(f, "/thread_depth")?),
                None => None,
            };
            return Ok(Tapped::Cosmetic {
                thread: size.data.is_some().then_some(thread),
                length,
            });
        }
        thread["modeled"] = json!(true);
        thread["ends"] = json!("flat");
        let tapering = matches!(
            size.standard,
            mitcad_model::features::ThreadStandard::Npt
                | mitcad_model::features::ThreadStandard::IsoTaper
        );
        if tapering {
            thread["taper"] = json!(true);
        }
        // The thread's depth counts from the wall's entry, below the head's
        // recess; MitCad's from the hole's start.
        let mut offset = None;
        let mut offset_now = 0.0;
        if h.thread_depth.is_some() {
            match &h.hole {
                k::HoleKind::Simple | k::HoleKind::Drilled { .. } => {
                    if !start.earlier.is_empty() {
                        offset = Some(start.earlier.join(" + "));
                    }
                }
                k::HoleKind::Counterbore { .. } => {
                    offset = Some(plus(&im.term(f, "/hole/cb_depth")?, &start.earlier));
                    offset_now = im.value_at(f, "/hole/cb_depth", Kind::Length)?;
                }
                k::HoleKind::Countersink { .. } => {
                    // Down the cone to the bore the thread sets.
                    let bore = match &size.data {
                        Some(data) if !tapering => format!("{} mm", data.minor),
                        _ => im.term(f, "/diameter")?,
                    };
                    let bore_width = match &size.data {
                        Some(data) if !tapering => data.minor,
                        _ => im.value_at(f, "/diameter", Kind::Length)?,
                    };
                    let (cone, angle) = (
                        im.term(f, "/hole/cs_diameter")?,
                        im.term(f, "/hole/cs_angle")?,
                    );
                    let mut down = format!("({cone} - {bore}) / 2 / tan({angle} / 2)");
                    offset_now = (im.value_at(f, "/hole/cs_diameter", Kind::Length)? - bore_width)
                        / 2.0
                        / (im.value_at(f, "/hole/cs_angle", Kind::Angle)? / 2.0).tan();
                    if later::has(f, "/hole/head_clearance") {
                        let head = im.term(f, "/hole/head_clearance")?;
                        down = format!("{down} + {head}");
                        offset_now += im.value_at(f, "/hole/head_clearance", Kind::Length)?;
                    }
                    offset = Some(plus(&down, &start.above));
                }
            }
        }
        // Its runout towards the bottom, past the threaded depth: MitCad's
        // fade, where the wall goes on that far.
        let mut fade = None;
        if let Some(runout) = &h.ease_out {
            let span = im.runout(f, runout, &size)?;
            let depth = match &h.thread_depth {
                Some(_) => Some(im.value_at(f, "/thread_depth", Kind::Length)?),
                None => None,
            };
            match (span, depth, bore_now) {
                (Some((e, slot)), Some(depth), Some(bore))
                    if !tapering && offset_now + depth + e <= bore + 1e-9 =>
                {
                    fade = Some(slot);
                }
                _ => notes
                    .push("its thread's runout is left out: the groove stops square".to_owned()),
            }
        }
        if later::has(f, "/face_as_drawn") && !tapering {
            notes.push(format!(
                "the tapped {designation} sets the bore to its minor diameter, where the file drills the hole's diameter"
            ));
        }
        Ok(Tapped::Modelled(Box::new(Modelled {
            thread,
            size,
            offset,
            depth: h.thread_depth.is_some(),
            fade,
        })))
    }
}

impl Modelled {
    /// The hole's `thread`, its values made.
    fn definition<K: Kernel>(
        self,
        im: &mut Importer<'_, '_, K>,
        f: &Feature,
    ) -> Result<Value, String> {
        let mut thread = self.thread;
        if let Some(custom) = im.custom_size(&self.size) {
            thread["custom"] = custom;
        }
        if self.depth {
            thread["length"] = json!(im.slot(f, "/thread_depth")?);
        }
        if let Some(offset) = &self.offset {
            thread["offset"] = json!(im.params.unnamed(im.doc, offset));
        }
        if let Some(slot) = self.fade {
            thread["fade"] = im.fade(f, slot)?;
        }
        Ok(thread)
    }
}
