// SPDX-License-Identifier: MIT
//! The end an ordinary body offers a threaded end (mitcad#6920;
//! `reference/assemblies.md`, "Gap: a threaded end in an ordinary body"): a
//! fitting's outside end in a drilled or tapped hole, its inside end on a
//! pipe's end or a stub. The body has no connection point with a thread, so
//! what one would say is read from the body: the thread its bore or its
//! round end carries, else the diameter; how long it is, whether it is open
//! at its far end, and its rim. The joint then stands by it as by a library
//! part's own end ([`crate::thread_seat`]).
//!
//! A joint takes its body's side so where that origin says it
//! (`FrameOverride::thread_end`), which Place Component writes: a joint made
//! before stands where it stood.
//!
//! The thread is read from the feature that gives it: a Thread feature or a
//! tapped hole of the design, also through the copies a pattern or a mirror
//! made, what a linked design records of its bodies' threads, and the
//! features of a derived part's design in the part's row. The recompute asks
//! here at the joint's place of the timeline, where the document's own list
//! of threads (`document/cosmetic_threads.rs`) is not made yet. A copy of
//! another size and a body scaled after its thread have the thread at the
//! size they have in that list (mitcad#7249, `crate::body_history`).

use std::sync::Arc;

use crate::body_history::{BodyHistory, WallsBefore, defined_scale};
use crate::build::LibrarySources;
use crate::copied_faces::{carries, copied, copiers, same_face};
use crate::datum::{SurfaceGeometry, Vec3};
use crate::document::wall_levels;
use crate::features::geom_ref::{GeomRef, Resolver};
use crate::features::joint::{JointOrigin, MountKind, MountValue, evaluated_mount_of};
use crate::features::renamed::find_face_in;
use crate::features::thread::ThreadScale;
use crate::features::{
    BaseDef, FeatureDef, FeatureEntry, MountThread, MountThreadSide, ThreadEnd, ThreadStandard,
    thread_table,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Axis, Cylinder, Kernel};
use crate::parameters::{ParamId, Parameters};
use crate::thread_mates::{COAXIAL, COAXIAL_ANGLE, ResolvedThread};
use crate::thread_seat::ThreadedEnd;
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;
use mitcad_vec3::{add_scaled, cross, distance, dot, norm, sub, unit};

/// How far two places along an axis may be apart and still be one, mm.
pub(crate) const NEAR: f64 = 1e-3;

/// How far a drilled hole's diameter may be past the range of its thread,
/// mm: the rounding of a drill size given to a tenth.
pub(crate) const HOLE_SLACK: f64 = 0.05;

/// How much larger than its thread a round end may be, mm: the outside
/// diameter of a steel pipe before its thread is cut (EN 10255) is up to
/// 0.7 mm over the thread's.
pub(crate) const STUB_OVER: f64 = 0.7;

/// A wall shallower than this part of its diameter, with a narrower bore
/// after it, is the seat a port has for a seal or a shoulder and not the
/// hole. (A pipe's port itself is often shorter than it is wide.)
pub(crate) const SEAT_DEPTH: f64 = 0.2;

/// A design whose features give its bodies' threads.
pub(crate) struct Design<'a, K: Kernel> {
    pub features: &'a [Arc<FeatureEntry>],
    pub params: &'a Parameters,
    pub sources: &'a LibrarySources,
    /// What became of its bodies, with the walls of cuts in its sheets
    /// (mitcad#7450), those a join used up too (mitcad#7782); None for a
    /// part's design, of which there are the definitions only.
    pub history: Option<BodyHistory<'a, K>>,
}

/// A line walls are looked for on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Line {
    pub origin: Vec3,
    /// A unit vector.
    pub along: Vec3,
}

impl Line {
    /// A line through `origin`; None along no direction.
    pub fn new(origin: Vec3, along: Vec3) -> Option<Self> {
        Some(Self {
            origin,
            along: unit(along)?,
        })
    }

    pub fn place(&self, point: Vec3) -> f64 {
        dot(sub(point, self.origin), self.along)
    }

    pub fn point(&self, place: f64) -> Vec3 {
        add_scaled(self.origin, self.along, place)
    }

    /// How far a point lies off the line.
    pub fn off(&self, point: Vec3) -> f64 {
        distance(point, self.point(self.place(point)))
    }

    /// Whether another line's direction and points on it lie on this one,
    /// either way along it.
    pub fn has(&self, direction: Vec3, points: &[Vec3]) -> bool {
        unit(direction).is_some_and(|d| norm(cross(d, self.along)) <= COAXIAL_ANGLE)
            && points.iter().all(|p| self.off(*p) <= COAXIAL)
    }
}

/// A cylindrical wall of a body on a line, its pieces together: `from` and
/// `to` are its ends along the line, `from` below `to`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Wall {
    pub faces: Vec<FaceName>,
    pub radius: f64,
    pub from: f64,
    pub to: f64,
    /// The cylinder's own axis points along the line, not against it.
    pub up: bool,
    /// The cone a cosmetic taper pipe thread made of its face, as wide as
    /// `radius` at its wide end: all of it is the thread.
    pub taper: bool,
}

impl Wall {
    pub fn length(&self) -> f64 {
        self.to - self.from
    }

    pub fn diameter(&self) -> f64 {
        2.0 * self.radius
    }

    /// The wall of a cylinder on `line`; None off it.
    fn of(line: &Line, faces: &[FaceName], cylinder: &Cylinder) -> Option<Self> {
        let start = cylinder.axis.origin;
        let along = unit(cylinder.axis.direction)?;
        let end = add_scaled(start, along, cylinder.length);
        if !line.has(along, &[start, end]) {
            return None;
        }
        let (a, b) = (line.place(start), line.place(end));
        Some(Self {
            faces: faces.to_vec(),
            radius: cylinder.radius,
            from: a.min(b),
            to: a.max(b),
            up: dot(along, line.along) > 0.0,
            taper: false,
        })
    }

    /// The wall of a cosmetic taper pipe thread's cone on `line`.
    fn of_taper<K: Kernel>(
        kernel: &K,
        shape: &K::Shape,
        line: &Line,
        faces: &[FaceName],
        internal: bool,
    ) -> Option<Self> {
        let face = faces.iter().find(|face| is_taper(face))?;
        let cone = kernel.face_cone(shape, face).ok()?;
        if cone.internal != internal || !line.has(cone.axis, &[cone.apex]) {
            return None;
        }
        let axis = Axis {
            origin: line.origin,
            direction: line.along,
        };
        let [from, to] = kernel
            .faces_along(shape, std::slice::from_ref(face), &axis)
            .ok()??;
        let apex = line.place(cone.apex);
        let wide = (from - apex).abs().max((to - apex).abs());
        Some(Self {
            faces: faces.to_vec(),
            radius: wide * cone.half_angle.tan(),
            from,
            to,
            up: true,
            taper: true,
        })
    }
}

/// Whether a face is the cone a cosmetic taper pipe thread made, or a copy
/// of one.
fn is_taper(face: &FaceName) -> bool {
    face.role == "thread_taper"
        || matches!(&face.key, Some(RoleKey::Face(inner)) if is_taper(inner))
}

/// A cylindrical or conical face of a body by its names, and the line it
/// is around where the kernel gave it with the names.
pub(crate) struct RoundFace {
    names: Vec<FaceName>,
    around: Option<Line>,
}

/// The cylindrical and conical faces of a body, in one pass over its
/// surfaces. `uneven`: of one scaled more one way than another, whose faces
/// are splines: what each of those lies on is asked (mitcad#7249).
pub(crate) fn round_faces<K: Kernel>(kernel: &K, shape: &K::Shape, uneven: bool) -> Vec<RoundFace> {
    let named = |names: &[String]| -> Vec<FaceName> {
        names.iter().filter_map(|name| name.parse().ok()).collect()
    };
    match kernel.face_geometries(shape) {
        Ok(all) => all
            .iter()
            .filter_map(|(names, surface)| {
                let names = named(names);
                let asked = match surface {
                    SurfaceGeometry::Other { kind } if uneven && kind == "bspline" => names
                        .first()
                        .and_then(|face| kernel.face_geometry(shape, face).ok()),
                    _ => None,
                };
                match asked.as_ref().unwrap_or(surface) {
                    SurfaceGeometry::Cylinder { origin, axis, .. }
                    | SurfaceGeometry::Cone { origin, axis, .. } => Some(RoundFace {
                        around: Line::new(*origin, *axis),
                        names,
                    }),
                    _ => None,
                }
            })
            .collect(),
        Err(_) => kernel.faces(shape).map_or_else(
            |_| Vec::new(),
            |all| {
                all.iter()
                    .filter(|info| matches!(info.surface.as_str(), "cylinder" | "cone"))
                    .map(|info| RoundFace {
                        names: named(&info.names),
                        around: None,
                    })
                    .collect()
            },
        ),
    }
}

/// The cylindrical walls of a body on `line` among its round faces `faces`,
/// hollow ones (`internal`) or the outside's, the highest along the line
/// first; pieces of one wall together. Only faces on the line are measured.
pub(crate) fn walls_among<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    faces: &[RoundFace],
    line: &Line,
    internal: bool,
) -> Vec<Wall> {
    let on: Vec<Vec<FaceName>> = faces
        .iter()
        .filter(|face| {
            face.around
                .is_none_or(|around| line.has(around.along, &[around.origin]))
        })
        .map(|face| face.names.clone())
        .collect();
    named_walls(kernel, shape, line, internal, &on)
}

/// [`walls_among`] of the faces `faces` alone, each by its names.
fn named_walls<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    line: &Line,
    internal: bool,
    faces: &[Vec<FaceName>],
) -> Vec<Wall> {
    let mut walls: Vec<Wall> = faces
        .iter()
        .filter_map(|names| {
            let cylinder = names
                .iter()
                .find_map(|face| kernel.face_cylinder(shape, face).ok());
            match cylinder {
                Some(cylinder) if cylinder.internal == internal => Wall::of(line, names, &cylinder),
                Some(_) => None,
                None => Wall::of_taper(kernel, shape, line, names, internal),
            }
        })
        .collect();
    walls.sort_by(|a, b| b.to.total_cmp(&a.to).then(a.radius.total_cmp(&b.radius)));
    let mut whole: Vec<Wall> = Vec::new();
    for wall in walls {
        let of_one = whole.iter_mut().find(|w| {
            (w.radius - wall.radius).abs() <= NEAR
                && wall.from <= w.to + NEAR
                && wall.to >= w.from - NEAR
        });
        match of_one {
            Some(w) => {
                w.from = w.from.min(wall.from);
                w.to = w.to.max(wall.to);
                w.faces.extend(wall.faces);
            }
            None => whole.push(wall),
        }
    }
    whole
}

/// The walls of the hole that opens at the place `mouth` of its line, from
/// there in (down the line): each goes on from the one before, across no
/// more than a step's cone (a countersink's is less deep than the hole after
/// it is wide).
pub(crate) fn run_from(walls: &[Wall], mouth: f64) -> Vec<Wall> {
    let mut run: Vec<Wall> = Vec::new();
    let mut end = mouth;
    for wall in walls.iter().filter(|wall| wall.from < mouth - NEAR) {
        if wall.to < end - wall.diameter() - NEAR {
            break;
        }
        end = end.min(wall.from);
        run.push(wall.clone());
    }
    run
}

/// The hole itself among the walls of a run: past a counterbore or a seat,
/// a wall shallower than `shallow` of its diameter with a narrower one
/// after it.
pub(crate) fn bore(run: &[Wall], shallow: f64) -> Option<&Wall> {
    run.iter().enumerate().find_map(|(i, wall)| {
        let seat = wall.length() < shallow * wall.diameter()
            && run[i + 1..].iter().any(|w| w.radius < wall.radius - NEAR);
        (!seat).then_some(wall)
    })
}

/// How much of a face a thread takes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Span {
    Whole,
    /// A part of it from an end: its low end along the face's own axis, or
    /// its high one.
    Part {
        length: f64,
        offset: f64,
        high: bool,
    },
    /// This length of it, from its free end.
    Of(f64),
}

/// The thread a face carries: its size and how much of the face it takes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FaceThread {
    pub thread: MountThread,
    span: Span,
}

impl FaceThread {
    /// It scaled by `scale`; None where its series has no size that small.
    fn scaled(mut self, scale: ThreadScale, recorded: Option<&ResolvedThread>) -> Option<Self> {
        if scale.is_none() {
            return Some(self);
        }
        match recorded {
            // (By the size it was given in its own design.)
            Some(thread) if scale.diameters != 1.0 => {
                self.thread =
                    sized_thread(self.thread.side, &thread.resized(scale.diameters).ok()?);
            }
            Some(_) => {}
            None => self.thread.resize(scale.diameters),
        }
        self.thread.nominal()?;
        self.span = match self.span {
            Span::Whole => Span::Whole,
            Span::Part {
                length,
                offset,
                high,
            } => Span::Part {
                length: length * scale.along,
                offset: offset * scale.along,
                high,
            },
            Span::Of(length) => Span::Of(length * scale.along),
        };
        Some(self)
    }

    /// Its ends along the line on `wall`, the lower one first.
    pub fn ends(&self, wall: &Wall) -> (f64, f64) {
        if wall.taper {
            return (wall.from, wall.to);
        }
        let (from, to) = match self.span {
            Span::Whole => (wall.from, wall.to),
            Span::Of(length) => (wall.to - length, wall.to),
            Span::Part {
                length,
                offset,
                high,
            } => {
                if high == wall.up {
                    (wall.to - offset - length, wall.to - offset)
                } else {
                    (wall.from + offset, wall.from + offset + length)
                }
            }
        };
        (from.max(wall.from), to.min(wall.to))
    }
}

/// An empty thread of a side, for a size to be read into.
pub(crate) fn unsized_thread(side: MountThreadSide) -> MountThread {
    MountThread {
        side,
        features: Vec::new(),
        standard: None,
        designation: None,
        major: None,
        pitch: None,
        right_handed: true,
        starts: 1,
        length: MountValue::Number(0.0),
        shoulder: None,
        rim: None,
        through: false,
        gap: None,
    }
}

/// A thread by its nominal size.
fn sized_thread(side: MountThreadSide, thread: &ResolvedThread) -> MountThread {
    MountThread {
        standard: Some(thread.basis),
        major: Some(MountValue::Number(thread.major)),
        pitch: Some(MountValue::Number(thread.pitch)),
        right_handed: thread.right_handed,
        starts: thread.starts,
        ..unsized_thread(side)
    }
}

/// `face` without the piece numbers of splits, those inside its name too.
fn unsplit(face: &FaceName) -> FaceName {
    let mut whole = face.clone();
    whole.split.clear();
    if let Some(RoleKey::Face(inner)) = &face.key {
        whole.key = Some(RoleKey::Face(Box::new(unsplit(inner))));
    }
    whole
}

/// A thread found by the name of a face.
struct Named {
    thread: FaceThread,
    /// The feature that threaded `original`, the face the one asked about
    /// is or is a copy of.
    by: FeatureUid,
    original: FaceName,
    /// What a linked design recorded of it.
    recorded: Option<ResolvedThread>,
}

/// Designs in designs are followed this far.
const DEPTH: usize = 16;

impl<K: Kernel> Design<'_, K> {
    fn entry(&self, uid: FeatureUid) -> Option<&FeatureEntry> {
        self.features
            .iter()
            .find(|entry| entry.uid == uid)
            .map(|entry| &**entry)
    }

    fn value(&self, id: Option<ParamId>) -> Option<f64> {
        id.and_then(|id| self.params.value(id))
    }

    /// The size a thread feature or a tapped hole gives, and what the
    /// lengths given for it are multiplied by: as it was given where there
    /// are results to tell what scaled its body ([`Design::thread_of`]),
    /// else with what the definitions say of that.
    fn size_of(&self, side: MountThreadSide, feature: FeatureUid) -> Option<(MountThread, f64)> {
        let mut thread = unsized_thread(side);
        thread.features = vec![feature];
        let along = if self.history.is_some() {
            thread.read_given(self.features, self.params);
            1.0
        } else {
            thread.read(self.features, self.params);
            defined_scale(self.features, self.params, feature)?
        };
        thread.nominal().is_some().then_some((thread, along))
    }

    /// The thread the face `face` carries, a copy of a threaded face too, at
    /// the size its feature gives; None on a face without one.
    fn thread_on(&self, side: MountThreadSide, face: &FaceName, depth: usize) -> Option<Named> {
        if depth > DEPTH {
            return None;
        }
        let face = unsplit(face);
        let def = |uid: FeatureUid| self.entry(uid).map(|entry| &entry.def);
        let at = |uid: FeatureUid| self.features.iter().position(|entry| entry.uid == uid);
        // The last thread feature on the face, on what it made of it or on
        // the face this one is a copy of.
        for entry in self.features.iter().rev().filter(|e| !e.suppressed) {
            let FeatureDef::Thread(thread) = &entry.def else {
                continue;
            };
            let on = thread.faces.iter().find_map(|threaded| {
                let threaded = unsplit(&threaded.face);
                let made = matches!(&face.key, Some(RoleKey::Face(inner))
                    if face.feature == entry.uid && same_face(inner, &threaded));
                let on = same_face(&face, &threaded)
                    || made
                    || copiers(&face, &threaded).is_some_and(|by| {
                        by.iter()
                            .all(|copier| carries(&def, &at, *copier, entry.uid))
                    });
                on.then_some(threaded)
            });
            let Some(original) = on else {
                continue;
            };
            let (size, along) = self.size_of(side, entry.uid)?;
            let span = self
                .value(thread.length)
                .map_or(Span::Whole, |length| Span::Part {
                    length: length * along,
                    offset: self.value(thread.offset).unwrap_or(0.0) * along,
                    high: thread.location == ThreadEnd::HighEnd,
                });
            return Some(Named {
                thread: FaceThread { thread: size, span },
                by: entry.uid,
                original,
                recorded: None,
            });
        }
        // What the feature that made the face gives it; a copy as the face
        // it copies.
        let mut face = &face;
        while let Some(inner) = copied(face) {
            face = inner;
        }
        let entry = self.entry(face.feature)?;
        let inner = match &face.key {
            Some(RoleKey::Face(inner)) => Some(&**inner),
            _ => None,
        };
        match &entry.def {
            FeatureDef::Hole(hole) => {
                let wall = |face: &FaceName| face.role.ends_with(".wall");
                if !wall(face) && !inner.is_some_and(wall) {
                    return None;
                }
                let thread = hole.thread.as_ref()?;
                let (size, along) = self.size_of(side, entry.uid)?;
                // Measured from the hole's start: the low end of its axis.
                let span = self
                    .value(thread.length)
                    .map_or(Span::Whole, |length| Span::Part {
                        length: length * along,
                        offset: self.value(thread.offset).unwrap_or(0.0) * along,
                        high: false,
                    });
                Some(Named {
                    thread: FaceThread { thread: size, span },
                    by: entry.uid,
                    original: wall_levels(face).pop()?,
                    recorded: None,
                })
            }
            FeatureDef::Base(base) => {
                let (thread, recorded) = recorded(side, base, face)?;
                Some(Named {
                    thread,
                    by: entry.uid,
                    original: face.clone(),
                    recorded: Some(recorded.clone()),
                })
            }
            FeatureDef::DerivedPart(part) if face.role == "part" => {
                let source = self.sources.get(part.source)?;
                let (values, pinned) =
                    crate::part_options::part_values(part, self.params, entry.uid);
                let made = crate::part_options::configure(
                    source,
                    part.config.as_deref(),
                    &values,
                    &pinned,
                )
                .ok()?;
                let design: Design<'_, K> = Design {
                    features: &made.state.features,
                    params: &made.state.parameters,
                    sources: &made.state.library_sources,
                    history: None,
                };
                Some(Named {
                    by: entry.uid,
                    original: face.clone(),
                    ..design.thread_on(side, inner?, depth + 1)?
                })
            }
            _ => None,
        }
    }

    /// The thread `named` of the face `face` of `body` at the size it has
    /// there: by the copies that made the face of the one that was threaded,
    /// and by what its bodies were scaled by since (mitcad#7249).
    fn there(&self, body: BodyUid, face: &FaceName, named: Named) -> Option<FaceThread> {
        let Some(history) = &self.history else {
            return Some(named.thread);
        };
        let levels = wall_levels(&unsplit(face));
        let copies: Vec<(FeatureUid, String)> = levels
            .iter()
            .position(|level| same_face(level, &named.original))
            .map_or(&[][..], |own| &levels[..own])
            .iter()
            .map(|copy| (copy.feature, copy.role.clone()))
            .collect();
        let scale = history.thread_scale(named.by, body, &copies, &named.original)?;
        named.thread.scaled(scale, named.recorded.as_ref())
    }

    /// The thread of a wall of the body `body`, by the first of its faces
    /// that has one; else that of a thread feature whose face a sketch
    /// change renamed to one of them.
    pub fn thread_of(
        &self,
        (kernel, shape, body): (&K, &K::Shape, BodyUid),
        side: MountThreadSide,
        wall: &Wall,
    ) -> Option<FaceThread> {
        let named = wall
            .faces
            .iter()
            .find_map(|face| Some((face, self.thread_on(side, face, 0)?)));
        if let Some((face, named)) = named {
            return self.there(body, face, named);
        }
        self.features
            .iter()
            .rev()
            .filter(|entry| !entry.suppressed)
            .filter_map(|entry| match &entry.def {
                FeatureDef::Thread(def) => Some((entry.uid, def)),
                _ => None,
            })
            .flat_map(|(by, def)| def.faces.iter().map(move |face| (by, face)))
            .filter(|(by, threaded)| {
                // (On a body that was joined to this one since too,
                // mitcad#7252.)
                let joined = || {
                    let read = WallsBefore::default();
                    self.history.is_some_and(|history| {
                        history
                            .wall_joined_to(*by, threaded.body, &threaded.face, &read)
                            .contains(&body)
                    })
                };
                (threaded.body == body || joined())
                    && kernel
                        .count_faces(shape, &threaded.face)
                        .is_ok_and(|found| found == 0)
            })
            .find_map(|(_, threaded)| {
                // (Of a sheet joined into its copy its own wall, mitcad#7790.)
                let taken = self.history.filter(|_| threaded.body != body);
                let taken = taken.and_then(|history| {
                    let brought = history.brought_to(body, shape);
                    match history.names_brought(&brought, threaded.body, &threaded.face) {
                        [wall] => Some(wall.clone()),
                        _ => None,
                    }
                });
                let walls = self.history.map(|history| history.cut_walls_on(body));
                let walls = walls.unwrap_or_default();
                let found = taken.or_else(|| {
                    find_face_in(kernel, shape, walls, &threaded.face)
                        .ok()
                        .flatten()
                })?;
                wall.faces
                    .iter()
                    .any(|face| same_face(&unsplit(face), &unsplit(&found)))
                    .then(|| self.thread_on(side, &threaded.face, 0))
                    .flatten()
                    .and_then(|named| self.there(body, &threaded.face, named))
            })
    }
}

/// The thread a linked design's body records for its face `face`, and the
/// record.
fn recorded<'a>(
    side: MountThreadSide,
    base: &'a BaseDef,
    face: &FaceName,
) -> Option<(FaceThread, &'a ResolvedThread)> {
    let Some(RoleKey::Index(number)) = &face.key else {
        return None;
    };
    // The body the face is of: each has its first face's number, else its
    // faces follow those of the body before it.
    let mut next = 0;
    let mut of = None;
    for body in &base.bodies {
        let first = body.first_face.unwrap_or(next);
        let faces = body.source.as_ref().map_or(0, |source| source.faces.len());
        next = first.saturating_add(u32::try_from(faces).unwrap_or(0));
        if first <= *number && of.is_none_or(|(before, _)| before <= first) {
            of = Some((first, body));
        }
    }
    let (first, body) = of?;
    let threads = body.source.as_ref()?.threads.as_ref()?;
    let place = number - first;
    let thread = threads
        .cosmetic
        .iter()
        .chain(&threads.modeled)
        .find(|thread| thread.faces.contains(&place) || thread.grooves.contains(&place))?;
    let span = Span::Of(distance(thread.start, thread.end));
    let sized = sized_thread(side, thread);
    Some((
        FaceThread {
            thread: sized,
            span,
        },
        thread,
    ))
}

/// The diameters a plain hole for a thread has, or a round end it goes onto:
/// from the inside thread's bore to the outside diameter.
pub(crate) fn plain_range(standard: ThreadStandard, major: f64, pitch: f64) -> (f64, f64) {
    (thread_table::basic_minor(standard, major, pitch), major)
}

/// Whether a plain hole (`internal`) or round end of a diameter is one for a
/// thread of the range `range`.
pub(crate) fn plain_fits(range: (f64, f64), diameter: f64, internal: bool) -> bool {
    let over = if internal { HOLE_SLACK } else { STUB_OVER };
    diameter >= range.0 - HOLE_SLACK && diameter <= range.1 + over
}

/// Whether a plain hole or round end is one for the thread `thread`; None
/// where its size is not known.
pub(crate) fn thread_goes(thread: &MountThread, diameter: f64, internal: bool) -> Option<bool> {
    let size = thread.nominal()?;
    let range = plain_range(size.basis, size.major, size.pitch);
    Some(plain_fits(range, diameter, internal))
}

/// A wall found on a body's shape, with its thread.
type Found<S> = Option<(S, Wall, Option<FaceThread>)>;

/// What a body offers a threaded end where a joint's origin is.
pub(crate) struct BodyEnd {
    pub end: ThreadedEnd,
    /// It has a thread, or a diameter the other end's thread is for.
    pub takes: bool,
}

/// The bodies an origin is on, with the faces it names: its face, an edge's
/// two; without faces where it is a joint origin of the component, on any of
/// what is linked or derived there.
fn picked<R: Resolver>(
    r: &mut R,
    design: &Design<'_, R::Kernel>,
    geometry: &GeomRef,
) -> (Vec<BodyUid>, Vec<Vec<FaceName>>) {
    match geometry {
        GeomRef::Face { body, face } => {
            let Ok(shape) = r.shape(*body) else {
                return (Vec::new(), Vec::new());
            };
            let found = crate::features::renamed::face_for(r, (*body, &shape), face);
            (
                vec![*body],
                found.into_iter().map(|face| vec![face]).collect(),
            )
        }
        GeomRef::Edge { body, edge } => {
            let Ok(shape) = r.shape(*body) else {
                return (Vec::new(), Vec::new());
            };
            let found = crate::features::renamed::edge_for(r, (*body, &shape), edge);
            let faces = found.map_or_else(
                |_| Vec::new(),
                |edge| edge.faces().iter().map(|face| vec![face.clone()]).collect(),
            );
            (vec![*body], faces)
        }
        GeomRef::Datum(uid) | GeomRef::Mount { feature: uid, .. } => {
            let Some(entry) = design.entry(*uid) else {
                return (Vec::new(), Vec::new());
            };
            if let FeatureDef::JointOrigin(def) = &entry.def
                && matches!(def.geometry, GeomRef::Face { .. } | GeomRef::Edge { .. })
            {
                return picked(r, design, &def.geometry);
            }
            let mut bodies = Vec::new();
            for other in design
                .features
                .iter()
                .filter(|other| other.component == entry.component && !other.suppressed)
            {
                match &other.def {
                    FeatureDef::Base(def) => bodies.extend(
                        (0u32..)
                            .take(def.bodies.len())
                            .map(|i| def.body_uid(other.uid, i)),
                    ),
                    FeatureDef::DerivedPart(_) => bodies.extend(
                        (0u32..)
                            .map(|i| BodyUid::new(other.uid, i))
                            .take_while(|body| r.shape(*body).is_ok()),
                    ),
                    _ => {}
                }
            }
            (bodies, Vec::new())
        }
        _ => (Vec::new(), Vec::new()),
    }
}

/// The diameter the mount frame an origin is on gives.
fn frame_diameter<K: Kernel>(
    design: &Design<'_, K>,
    geometry: &GeomRef,
    kind: MountKind,
) -> Option<f64> {
    let entry = design.features.iter().find(|entry| match geometry {
        GeomRef::Datum(uid) => entry.uid == *uid,
        GeomRef::Mount { .. } => {
            matches!(&entry.def, FeatureDef::JointOrigin(def) if def.geometry == *geometry)
        }
        _ => false,
    })?;
    let FeatureDef::JointOrigin(def) = &entry.def else {
        return None;
    };
    evaluated_mount_of(&entry.name, def, design.params, design.features)?
        .ok()
        .filter(|spec| spec.kind == kind)?
        .diameter_mm()
}

/// What the body the origin `origin` is on offers the threaded end `other`:
/// its bore for an outside end, its round end for an inside one, on the
/// origin's axis (z out of the body, `local` in the body's component). None
/// where the body has no such wall there.
pub(crate) fn body_end<R: Resolver>(
    r: &mut R,
    design: &Design<'_, R::Kernel>,
    origin: &JointOrigin,
    local: &Transform,
    other: &MountThread,
) -> Option<BodyEnd> {
    let (side, kind) = match other.side {
        MountThreadSide::Outside => (MountThreadSide::Inside, MountKind::Hole),
        MountThreadSide::Inside => (MountThreadSide::Outside, MountKind::Shaft),
    };
    let internal = side == MountThreadSide::Inside;
    let line = Line::new(
        local.apply_point([0.0; 3]),
        local.apply_vector([0.0, 0.0, 1.0]),
    )?;
    let (bodies, faces) = picked(r, design, &origin.geometry);
    let shallow = if internal { SEAT_DEPTH } else { 0.0 };
    // The wall there: one with a thread first, else the hole itself.
    let mut found: Found<<R::Kernel as Kernel>::Shape> = None;
    for body in bodies {
        let Ok(shape) = r.shape(body) else {
            continue;
        };
        let kernel = r.kernel();
        let own = named_walls(kernel, &shape, &line, internal, &faces);
        let threaded = |walls: &[Wall]| {
            walls.iter().find_map(|wall| {
                let thread = design.thread_of((kernel, &shape, body), side, wall)?;
                Some((wall.clone(), thread))
            })
        };
        if let Some((wall, thread)) = threaded(&own) {
            found = Some((shape, wall, Some(thread)));
            break;
        }
        let uneven = design
            .history
            .is_some_and(|history| history.steps.uneven(body));
        let round = round_faces(kernel, &shape, uneven);
        let run = run_from(&walls_among(kernel, &shape, &round, &line, internal), NEAR);
        if let Some((wall, thread)) = threaded(&run) {
            found = Some((shape, wall, Some(thread)));
            break;
        }
        if found.is_none()
            && let Some(wall) = bore(&run, shallow).or_else(|| bore(&own, shallow))
        {
            found = Some((shape, wall.clone(), None));
        }
    }
    let given = frame_diameter(design, &origin.geometry, kind);
    let Some((shape, wall, thread)) = found else {
        // A mount frame that gives its hole's diameter: at its rim.
        let diameter = given?;
        return Some(BodyEnd {
            end: ThreadedEnd::on_body(
                MountThread {
                    length: other.length.clone(),
                    through: internal,
                    ..unsized_thread(side)
                },
                None,
                *local,
                Some(diameter),
            ),
            takes: thread_goes(other, diameter, internal).unwrap_or(false),
        });
    };
    let kernel = r.kernel();
    let (bottom, _) = thread
        .as_ref()
        .map_or((wall.from, wall.to), |thread| thread.ends(&wall));
    // The rim: the wall's end, past the cone that opens it where a shoulder
    // comes against it or the end goes into the other part.
    let to_cone = !internal || other.shoulder.is_some();
    let rim = if to_cone {
        opening(kernel, &shape, &line, &wall, internal)
    } else {
        wall.to
    };
    let through =
        internal && bottom <= wall.from + NEAR && is_open(kernel, &shape, &line, &wall, rim);
    let plain = thread
        .is_none()
        .then(|| given.unwrap_or_else(|| wall.diameter()));
    let size = thread.map_or_else(|| unsized_thread(side), |thread| thread.thread);
    let end = ThreadedEnd::on_body(
        MountThread {
            length: MountValue::Number((rim - bottom).max(NEAR)),
            rim: internal.then_some(MountValue::Number(rim)),
            through,
            ..size
        },
        (!internal).then_some(rim),
        *local,
        plain,
    );
    Some(BodyEnd {
        end,
        takes: plain.is_none_or(|d| thread_goes(other, d, internal).unwrap_or(false)),
    })
}

/// The end of a body whose wall is not found (its faces are not there now):
/// where the origin is, as long as the other end, so that the joint stands
/// as it did and says nothing of a fit it cannot tell.
pub(crate) fn unknown_end(local: &Transform, other: &MountThread) -> ThreadedEnd {
    let side = match other.side {
        MountThreadSide::Outside => MountThreadSide::Inside,
        MountThreadSide::Inside => MountThreadSide::Outside,
    };
    let internal = side == MountThreadSide::Inside;
    ThreadedEnd::on_body(
        MountThread {
            length: other.length.clone(),
            through: internal,
            ..unsized_thread(side)
        },
        None,
        *local,
        None,
    )
}

/// The upper end of a wall with the cone that opens it (a countersink, a
/// chamfer), along the line.
fn opening<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    line: &Line,
    wall: &Wall,
    internal: bool,
) -> f64 {
    opens_at(kernel, shape, line, wall, internal).0
}

/// [`opening`] with the radius there: the wall's own without a cone.
pub(crate) fn opens_at<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    line: &Line,
    wall: &Wall,
    internal: bool,
) -> (f64, f64) {
    let cylinder = Cylinder {
        axis: Axis {
            origin: line.point(wall.from),
            direction: line.along,
        },
        radius: wall.radius,
        length: wall.length(),
        internal,
    };
    let plain = (wall.to, wall.radius);
    let Ok(cones) = kernel.end_cones(shape, &cylinder) else {
        return plain;
    };
    cones
        .iter()
        .filter(|cone| (wall.from + cone.junction - wall.to).abs() <= NEAR)
        .map(|cone| {
            let wider = cone.slope * (cone.far - cone.junction);
            let radius = wall.radius + if internal { wider } else { -wider };
            (wall.from + cone.far, radius)
        })
        .fold(plain, |most, one| if one.0 > most.0 { one } else { most })
}

/// Whether a hole is open at the far end of its wall: no material on its
/// axis there, past the point a drill leaves. One the kernel cannot tell
/// counts as open, which says nothing of a bottom.
fn is_open<K: Kernel>(kernel: &K, shape: &K::Shape, line: &Line, wall: &Wall, rim: f64) -> bool {
    let past = wall.from - 1.2 * wall.radius;
    kernel
        .segment_crossings(shape, line.point(rim), line.point(past))
        .map_or(true, |crossings| {
            !crossings.iter().any(|(_, enters)| *enters)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(diameter: f64, to: f64, from: f64) -> Wall {
        Wall {
            faces: Vec::new(),
            radius: diameter / 2.0,
            from,
            to,
            up: true,
            taper: false,
        }
    }

    #[test]
    fn a_seat_is_not_the_hole_and_a_run_ends_at_a_gap() {
        // A counterbore, the hole, and a hole of another lug below it.
        let walls = [
            wall(18.0, 0.0, -6.0),
            wall(9.0, -6.0, -20.0),
            wall(9.0, -60.0, -70.0),
        ];
        let run = run_from(&walls, 0.0);
        assert_eq!(run.len(), 2);
        assert_eq!(bore(&run, 1.0).unwrap().diameter(), 9.0);
        // Deeper than its share: the hole itself.
        assert_eq!(bore(&run, SEAT_DEPTH).unwrap().diameter(), 18.0);
        // Nothing narrower after it: a shallow hole is a hole.
        assert_eq!(bore(&run[1..], 4.0).unwrap().diameter(), 9.0);
    }

    #[test]
    fn the_part_of_a_face_a_thread_takes_is_measured_from_its_own_end() {
        let of = |span| FaceThread {
            thread: unsized_thread(MountThreadSide::Inside),
            span,
        };
        let part = |high| {
            of(Span::Part {
                length: 10.0,
                offset: 1.0,
                high,
            })
        };
        // The hole's axis points into the material: against the line.
        let mut down = wall(8.0, 0.0, -30.0);
        down.up = false;
        assert_eq!(part(false).ends(&down), (-11.0, -1.0));
        assert_eq!(part(true).ends(&down), (-29.0, -19.0));
        let up = wall(8.0, 0.0, -30.0);
        assert_eq!(part(true).ends(&up), (-11.0, -1.0));
        assert_eq!(of(Span::Whole).ends(&up), (-30.0, 0.0));
        assert_eq!(of(Span::Of(40.0)).ends(&up), (-30.0, 0.0));
    }
}
