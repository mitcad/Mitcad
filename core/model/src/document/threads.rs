// SPDX-License-Identifier: MIT
//! The threads on the bodies at the timeline marker, cosmetic or modelled,
//! from thread features and tapped holes, with what a view needs to draw
//! them: the `threads` query's list ([`Document::threads_json_of`]). The
//! `interference` query recognises mating threads from the same resolver
//! (mitcad#6575, `document/cosmetic_threads.rs`), also those of linked
//! designs, whose bodies record theirs when the design is read.
//!
//! A thread is measured as it was cut and then taken to where the later
//! moves and scales of its body put it, at the size it has there
//! (mitcad#7249, `crate::body_history`): the part, the end chamfers and the
//! undercut given for it are lengths of the body as that was then.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde_json::{Value, json};

use self::cone_left::{ConeCutOn, ConeNow};
use super::copied_holes::{carry_placed, carry_thread};
use super::cosmetic_threads::is_copier;
use super::thread_ends::NEAR;
use super::{CopiedHole, Document};
use crate::FeatureStatus;
use crate::body_history::{BodyHistory, BodySteps, BodyStretch, Brought, WallsBefore, Way};
use crate::copied_faces::{self, between, copied, copies_between, same_face};
use crate::features::HolePlacement;
use crate::features::cut_walls::{CutWalls, OwnNames};
use crate::features::hole::{HoleDef, ThreadedWall, hole_face, scaled_thread_size};
use crate::features::thread::{
    CREST_ON_FACE, CustomSize, DEFAULT_CHAMFER_ANGLE, PlacedThread, ThreadDef, ThreadScale,
    UndercutForm, default_chamfer_diameter, undercut,
};
use crate::features::thread_table;
use crate::features::{
    FeatureDef, FeatureEntry, GeomRef, ThreadData, ThreadEnd, ThreadSize, ThreadStandard,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Axis, ConeFace, Cylinder, Kernel, Plane};
use crate::model_table::ModelTable;
use crate::parameters::{ParamId, Parameters};
use crate::recompute::ChangeHead;
use crate::sheet::pick::{PickedFace, parse_face};
use crate::sheet::{SheetCurveId, SheetDomainRef};
use crate::thread_mates::{self, COAXIAL, GivenSize};
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;

// The threads on the walls of holes, for CAM (mitcad#7247).
mod wall_threads;
pub use wall_threads::{ThreadStart, WallThread, WallThreads};

// What a picked face is to the threads and holes on it (mitcad#7790).
mod picked_walls;

// What later features left of tapering threads' cones (mitcad#7638).
mod cone_left;
// The copies of threads, measured where they were cut (mitcad#7425).
mod joined_copies;

/// (length, offset, from the high end) of a partial thread.
type Part = Option<(f64, f64, bool)>;

/// A face's copies, outermost first, each by its copying feature and its
/// role.
type CopyTrail = [(FeatureUid, String)];

/// What the query reads of a thread's definition.
#[derive(Clone)]
struct ThreadOf<'a> {
    entry: &'a FeatureEntry,
    /// The feature that made the thread's faces (its chamfers', its
    /// undercut's, its cone's): `entry`, or the pattern or mirror that put a
    /// Thread feature on the face by its place (mitcad#6742).
    by: FeatureUid,
    /// The faces `by` put threads on by their places, where it is a pattern
    /// or mirror.
    placed: &'a [PlacedThread],
    size: ThreadSize,
    /// The size's dimensions: the table's, or a custom thread's of its
    /// parameters' values (mitcad#893); None when there are none.
    data: Option<ThreadData>,
    /// The number of starts (mitcad#893).
    starts: u32,
    modeled: bool,
    part: Part,
    /// The end chamfers asked for (mitcad#304): the angle and the diameter
    /// (the size's default without).
    chamfer: Option<(f64, Option<f64>)>,
    /// A modelled thread's major and minor diameters when given, and its
    /// radial clearance: where its crest and root lie.
    profile: (Option<(f64, f64)>, f64),
    /// The pitch diameter given with those diameters.
    pitch_diameter: Option<f64>,
    /// The feature threads faces of the bodies before it (a thread
    /// feature), not faces it makes itself (a hole's walls).
    on_input: bool,
    /// A taper pipe thread that tapers (mitcad#733).
    tapers: bool,
    /// Over the whole face, with both or neither end free, a tapering
    /// thread starts at the high end of the axis of the face's cylinder (a
    /// thread feature's `location`, as the feature asks the kernel for it;
    /// mitcad#5137).
    starts_high: bool,
    /// A thread undercut (mitcad#3137): the groove at the thread's end
    /// shortens it where its part reaches the face's end.
    undercut: Option<UndercutOf>,
    /// A custom thread's size: a scaled copy's thread is its major diameter
    /// scaled at its pitch (mitcad#5684).
    custom: Option<&'a CustomSize>,
    /// The size given, of a scaled copy ([`ThreadOf::scaled`]).
    given: Option<GivenSize>,
    /// Listed with where it reaches ([`Listing::reach`]).
    reach: bool,
    /// Measured on the bodies as its feature left them, not at the marker:
    /// the original a modelled thread's copy is the image of
    /// (mitcad#6703).
    as_made: bool,
    /// The face as it was before the thread where that is known besides
    /// ([`ConeCut::wall`]).
    wall: Option<CutWall>,
    /// What moved and scaled the bodies.
    steps: Arc<BodySteps>,
    /// How much wider and longer the scales of its bodies made the thread
    /// since it was cut, where that is known ([`copy_thread`]); None: to be
    /// read where it is measured. `data`, `part` and the rest are as it was
    /// cut.
    stretched: Option<BodyStretch>,
    /// The body its feature cut it on, where it is asked for on one that was
    /// made of that by a join or a split ([`TakenFace`], mitcad#7420), or on
    /// its own that others were joined into or a feature changed since
    /// ([`Document::kept_on`]); a copy's, the body that what it is the image
    /// of was cut on.
    came: Option<Came>,
    /// A cosmetic tapering thread as long as it was cut, whatever later
    /// features left of its cone: what its copies take their place from
    /// (mitcad#7638).
    as_cut: bool,
    /// The name its face has on the body, where the sheet there names it
    /// anew ([`TakenFace::wall`], mitcad#7790).
    found: Option<FaceName>,
}

/// Where a thread's face came from to a body made of the one it was cut on.
#[derive(Clone, Copy)]
struct Came {
    from: BodyUid,
    /// What it was moved and scaled by since; None where a feature kept no
    /// motion.
    moved: Option<Transform>,
}

/// A face that a Thread feature, the pattern or mirror that repeated one, or a
/// tapped hole (mitcad#7421) threaded, on a body that was made of its own by a
/// join or a split since (mitcad#7420).
pub(super) struct TakenFace {
    /// That feature.
    by: FeatureUid,
    /// The face as the feature found it.
    face: FaceName,
    on: BodyUid,
    /// The name it has there, where a sheet built again names it by its curve
    /// (mitcad#7790).
    wall: Option<FaceName>,
    came: Came,
    /// A Scale was among what it was moved by.
    scaled: bool,
}

impl TakenFace {
    /// As the faces that Thread features thread themselves are listed, by the
    /// name it has there.
    pub(super) fn threaded(&self) -> (BodyUid, FaceName, FeatureUid) {
        let face = self.wall.as_ref().unwrap_or(&self.face);
        (self.on, face.clone(), self.by)
    }
}

/// A copy of a face as it was before the thread was cut into it.
#[derive(Clone, Copy)]
struct CutWall {
    cylinder: Cylinder,
    /// Whether a thread over the whole of it starts at the high end of its
    /// axis.
    high: bool,
    /// The feature that cut the thread: the pattern or mirror that made the
    /// copy with it, or that of the face which the copy is the image of.
    by: FeatureUid,
}

/// A size's dimensions and starts with the values `params`: a custom
/// thread's of its values, else the table's; the starts given, else the
/// designation's (mitcad#893). `own_profile`: the thread gives its
/// profile's diameters, so that a custom size's calculated profile needs no
/// core (mitcad#7288).
fn sized(
    params: &Parameters,
    size: &ThreadSize,
    custom: Option<&CustomSize>,
    own_profile: bool,
    starts: Option<ParamId>,
) -> (Option<ThreadData>, u32) {
    let value = |id: ParamId| params.value(id);
    let data = match custom {
        Some(c) => value(c.major)
            .zip(value(c.pitch))
            .and_then(|(major, pitch)| c.data_for(major, pitch, own_profile).ok()),
        None => size.data().ok(),
    };
    let starts = starts
        .and_then(value)
        .map(|n| n.round().max(1.0) as u32)
        .or(data.as_ref().map(|d| d.starts))
        .unwrap_or(1);
    (data, starts)
}

/// The thread of the tapped hole `entry` with the values `params`: the
/// design's, or those a pattern built a copy with (mitcad#6736). None for a
/// hole without a thread and for other features.
fn hole_thread<'a>(
    entry: &'a FeatureEntry,
    params: &Parameters,
    reach: bool,
    steps: &Arc<BodySteps>,
) -> Option<ThreadOf<'a>> {
    let FeatureDef::Hole(def) = &entry.def else {
        return None;
    };
    let thread = def.thread.as_ref()?;
    let value = |id: Option<ParamId>| id.and_then(|id| params.value(id));
    // Measured from the hole's start: the low end of the wall's axis, which
    // points into the material.
    let part =
        value(thread.length).map(|length| (length, value(thread.offset).unwrap_or(0.0), false));
    let size = thread.size();
    let (data, starts) = sized(params, &size, thread.custom.as_ref(), false, thread.starts);
    // Its recess (mitcad#3137), the ends measured from the hole's start (the
    // wall's low end), so that its `end` is the deep one.
    let undercut = thread
        .undercut
        .as_ref()
        .filter(|_| !thread.tapers())
        .map(|u| UndercutOf {
            form: u.form,
            width: value(u.width),
            ends: u.ends.low_high(ThreadEnd::LowEnd),
        });
    Some(ThreadOf {
        entry,
        by: entry.uid,
        placed: &[],
        size,
        data,
        starts,
        modeled: thread.modeled,
        part,
        chamfer: None,
        profile: (None, value(thread.radial_clearance).unwrap_or(0.0)),
        pitch_diameter: None,
        on_input: false,
        tapers: thread.tapers(),
        // (The hole's start, from its wall, mitcad#5137.)
        starts_high: false,
        undercut,
        custom: thread.custom.as_ref(),
        given: None,
        reach,
        as_made: false,
        wall: None,
        steps: Arc::clone(steps),
        stretched: None,
        came: None,
        as_cut: false,
        found: None,
    })
}

/// The thread of the thread feature `entry`, defined by `def`, with the
/// values `params`.
fn feature_thread<'a>(
    entry: &'a FeatureEntry,
    def: &'a ThreadDef,
    params: &Parameters,
    reach: bool,
    steps: &Arc<BodySteps>,
) -> ThreadOf<'a> {
    let value = |id: Option<ParamId>| id.and_then(|id| params.value(id));
    let part = value(def.length).map(|length| {
        (
            length,
            value(def.offset).unwrap_or(0.0),
            def.location == ThreadEnd::HighEnd,
        )
    });
    let chamfer = def.chamfer.map(|_| {
        (
            value(def.chamfer_angle).unwrap_or(DEFAULT_CHAMFER_ANGLE),
            value(def.chamfer_diameter),
        )
    });
    let diameters = def
        .diameters
        .as_ref()
        .and_then(|d| Some((value(Some(d.major))?, value(Some(d.minor))?)));
    let pitch_diameter = value(def.diameters.as_ref().map(|d| d.pitch));
    let (data, starts) = sized(
        params,
        &def.thread,
        def.custom.as_ref(),
        def.diameters.is_some(),
        def.starts,
    );
    // Its undercut (mitcad#3137), the ends measured from `location`, as the
    // feature asks the kernel for them.
    let undercut = def
        .undercut
        .as_ref()
        .filter(|_| !def.tapers())
        .map(|u| UndercutOf {
            form: u.form,
            width: value(u.width),
            ends: u.ends.low_high(def.location),
        });
    ThreadOf {
        entry,
        by: entry.uid,
        placed: &[],
        size: def.thread.clone(),
        data,
        starts,
        modeled: def.modeled,
        part,
        chamfer,
        profile: (diameters, value(def.radial_clearance).unwrap_or(0.0)),
        pitch_diameter,
        on_input: true,
        tapers: def.tapers(),
        starts_high: def.location.is_high(),
        undercut,
        custom: def.custom.as_ref(),
        given: None,
        reach,
        as_made: false,
        wall: None,
        steps: Arc::clone(steps),
        stretched: None,
        came: None,
        as_cut: false,
        found: None,
    }
}

/// Whether the thread of the tapped hole `entry` takes a parameter's value,
/// so that a pattern may build a copy with another ([`hole_thread`]).
fn takes_values(entry: &FeatureEntry) -> bool {
    let FeatureDef::Hole(def) = &entry.def else {
        return false;
    };
    def.thread.as_ref().is_some_and(|t| {
        t.length.is_some() || t.offset.is_some() || t.custom.is_some() || t.starts.is_some()
    })
}

impl ThreadOf<'_> {
    /// The thread of a copy scaled by `factor` (a Size per Step's copy of
    /// a tapped hole, mitcad#5684): at the size the copy takes, as the copy
    /// is built ([`scaled_thread_size`]: the size of its series at or below
    /// its major diameter times the factor, a custom thread's major
    /// diameter times it at its pitch). None where no size is that small
    /// (the pattern makes no such copy of a hole) or the thread has no
    /// size.
    ///
    /// `along`: what the copy was scaled by along its axis after it was
    /// built ([`copy_thread`], mitcad#6730), its thread's length and offset
    /// too; 1 for a copy built again, whose thread is as long as the
    /// original's. The diameters given for the profile are the original
    /// size's: the copy has its own size's (mitcad#6741,
    /// [`crate::features::thread::ThreadDef`]'s `ThreadScale`). A copy of a
    /// scaled copy takes its size from the size given, scaled by both.
    fn scaled(&self, factor: f64, along: f64) -> Option<Self> {
        let original = self.data.as_ref()?;
        let standard = self.size.standard;
        let (data, given) = match &self.given {
            None => (
                scaled_thread_size(standard, self.custom, original, factor).ok()?,
                GivenSize::of(standard, original).scaled(factor),
            ),
            Some(given) => {
                let given = given.scaled(factor);
                let basis = self.custom.map_or(standard, |c| c.basis.standard());
                (given.size(basis, original.pitch)?, given)
            }
        };
        Some(Self {
            data: Some(data),
            given: Some(given),
            part: self
                .part
                .map(|(length, offset, high)| (length * along, offset * along, high)),
            chamfer: self
                .chamfer
                .map(|(angle, diameter)| (angle, diameter.map(|d| d * factor))),
            profile: (None, self.profile.1),
            pitch_diameter: None,
            undercut: self.undercut.map(|u| UndercutOf {
                width: u.width.map(|width| width * along),
                ..u
            }),
            ..self.clone()
        })
    }

    /// The thread as a pattern or mirror put it on a face by its place,
    /// scaled by `scale` ([`PlacedThread::scale`], mitcad#7129).
    fn put_at(&self, scale: ThreadScale) -> Option<Self> {
        if scale.is_none() {
            Some(self.clone())
        } else {
            self.scaled(scale.diameters, scale.along)
        }
    }

    /// The thread at the size it has in a body scaled after it
    /// ([`BodyStretch::size_factor`], mitcad#7249): its size, its starts and
    /// its given size are to be read of it, not its lengths. None where no
    /// size is that small.
    fn at_size(&self, stretched: BodyStretch) -> Option<Self> {
        let factor = stretched.size_factor();
        if factor == 1.0 {
            Some(self.clone())
        } else {
            self.scaled(factor, 1.0)
        }
    }

    /// Whether it changes nothing of the face it is on.
    fn is_plain_cosmetic(&self) -> bool {
        !self.modeled && !self.tapers && self.undercut.is_none()
    }

    /// The feature that cut the thread into the face it is measured on.
    fn cut_by(&self) -> FeatureUid {
        self.wall.map_or(self.by, |wall| wall.by)
    }
}

/// What the query reads of a thread's undercut (mitcad#3137): its form,
/// its width when given (the table's row for the pitch without), and the
/// ends (low, high) along the axis of the face's cylinder it is at.
#[derive(Clone, Copy)]
struct UndercutOf {
    form: UndercutForm,
    width: Option<f64>,
    ends: (bool, bool),
}

impl UndercutOf {
    /// The groove's width on a thread of `data`, on an internal or an
    /// external face; none for a pitch the tables have no row for and no
    /// width given (the feature fails then).
    fn width(&self, data: &ThreadData, internal: bool) -> Option<f64> {
        self.width
            .or_else(|| undercut::table_size(data, internal, self.form).map(|size| size.width))
    }
}

/// A thread's span `from`..`to` along a face `whole` long, as it was
/// before the thread, less its undercut (mitcad#3137) as the kernel cuts
/// it: where the part reaches the face's end at an end with an undercut,
/// the groove takes the face's last `width` there and the thread stops at
/// the groove; where the part ends inside the face, the groove lies past
/// it and the thread keeps its end.
fn undercut_span((from, to): (f64, f64), whole: f64, ends: (bool, bool), width: f64) -> (f64, f64) {
    const NEAR: f64 = 1e-6;
    let from = if ends.0 && from <= NEAR {
        from.max(0.0) + width
    } else {
        from
    };
    let to = if ends.1 && to >= whole - NEAR {
        to.min(whole) - width
    } else {
        to
    };
    (from, to)
}

/// How the threads are listed ([`Document::threads_listed`]).
#[derive(Clone, Copy)]
pub(crate) struct Listing {
    /// Only the threads a view draws (cosmetic ones).
    pub cosmetic: bool,
    /// For mating threads (mitcad#6575): each with where it reaches with
    /// the end chamfers its feature made (`reach_start`, `reach_end`), its
    /// basis and its starts always; a modelled thread with the diameters of
    /// its crest and root, whether its own diameters add material, and its
    /// copies too (mitcad#6703); a cosmetic tapering one with its cone's
    /// face (`cone`, mitcad#6756), and with how much of it is gone where it
    /// started (`start_gone`, mitcad#7638).
    pub reach: bool,
}

/// A thread that could not be measured for [`Listing::reach`].
#[derive(Clone)]
pub(crate) struct Missed {
    pub body: BodyUid,
    pub modeled: bool,
    /// A copy at another size: a modelled thread's, or a cosmetic one's
    /// that no size of its series suits (mitcad#7033), also one in a body
    /// scaled after it (mitcad#7249).
    pub resized: bool,
    /// The face of such a copy (mitcad#7221).
    pub face: Option<FaceName>,
}

impl<K: Kernel> Document<K> {
    /// The bodies feature `feature` set, in order.
    pub(super) fn bodies_set_by(&self, feature: FeatureUid) -> Vec<BodyUid> {
        self.feature_result(feature)
            .and_then(|result| result.output.as_deref())
            .into_iter()
            .flat_map(|output| output.changes.heads())
            .filter_map(|head| match head {
                ChangeHead::Set(uid, _) => Some(*uid),
                ChangeHead::Remove(_) => None,
            })
            .collect()
    }

    /// Where the faces `threaded`, each on the body that the feature with it
    /// threaded it on (a tapped hole's walls too, mitcad#7421), are on other
    /// bodies at the marker, which those bodies were joined into or split off
    /// to since (mitcad#7420): once for each way a face came there
    /// ([`crate::body_history::BodyHistory::ways`]). Copies of them have names
    /// of their own and are not among them.
    pub(super) fn faces_taken(
        &self,
        steps: &BodySteps,
        before: &WallsBefore,
        threaded: &[(BodyUid, FaceName, FeatureUid)],
    ) -> Vec<TakenFace> {
        if threaded.is_empty() {
            return Vec::new();
        }
        let joined = self.joined_bodies(steps);
        let kernel = self.kernel();
        let history = self.body_history(steps);
        let mut brought: HashMap<BodyUid, Brought> = HashMap::new();
        let mut taken = Vec::new();
        for (from, face, by) in threaded {
            let mut on = joined.iter().filter(|(_, of)| of.contains(from)).peekable();
            if on.peek().is_none() {
                continue;
            }
            // (A sketch change's new name too.)
            let face = self
                .body_before(*by, *from)
                .and_then(|shape| find_face(kernel, shape, history.cut_walls_on(*from), face))
                .unwrap_or_else(|| face.clone());
            for (body, _) in on {
                let Some(shape) = self.body_shape(*body) else {
                    continue;
                };
                let brought = brought
                    .entry(*body)
                    .or_insert_with(|| history.brought_to(*body, shape));
                // As the joined sheet tells: a copy that it was joined to has
                // a wall of the same cut (mitcad#7790).
                let wall = match history.names_brought(brought, *from, &face) {
                    [wall] => Some(wall.clone()),
                    _ => {
                        // (Also of the sheets that joins used up,
                        // mitcad#7782.)
                        let walls = history.cut_walls_on(*body);
                        let there = is_left(kernel, shape, walls, *by, &face)
                            && self.lies_where_taken(
                                &history,
                                (*by, *from, &face),
                                (*body, shape),
                                before,
                            );
                        if !there {
                            continue;
                        }
                        self.renamed_on((*body, shape), &history.own_on(*body), &face)
                    }
                };
                for way in history.ways(*by, *body, &[], &face, before) {
                    if way.body == *from {
                        taken.push(TakenFace {
                            by: *by,
                            face: face.clone(),
                            on: *body,
                            wall: wall.clone(),
                            came: Came {
                                from: *from,
                                moved: way.moved,
                            },
                            scaled: way.scaled,
                        });
                    }
                }
            }
        }
        taken
    }

    /// Whether the wall that `shape`, the body `body` at the marker, has for
    /// the face `face` of `from` lies where the joins took that to
    /// (mitcad#7782), the feature `by` having threaded it there. Where a sheet
    /// feature named it anew it is known by the name of the cut that made it,
    /// and a copy of a sheet has a wall of that cut too, at another place.
    /// True for a wall under its own name, and where the two cannot be
    /// compared.
    fn lies_where_taken(
        &self,
        history: &BodyHistory<'_, K>,
        (by, from, face): (FeatureUid, BodyUid, &FaceName),
        (body, shape): (BodyUid, &K::Shape),
        before: &WallsBefore,
    ) -> bool {
        let kernel = self.kernel();
        let cylinder = |shape: &K::Shape, name: &FaceName| kernel.face_cylinder(shape, name).ok();
        let compared = || {
            let walls = history.cut_walls_on(body);
            let now = find_face(kernel, shape, walls, face).filter(|now| now != face)?;
            // (As the join found it: a fold may have moved it on its body
            // since it was threaded.)
            let (last, was) = history.taken_from(by, from, body)?;
            let found = find_face(kernel, was, history.cut_walls_on(from), face)?;
            let was = cylinder(was, &found)?;
            let now = cylinder(shape, &now)?;
            let ways = history.ways(last, body, &[], face, before);
            let mut places = ways
                .iter()
                .filter(|way| way.body == from && !way.scaled)
                .filter_map(|way| carried(&was, &way.moved?))
                .peekable();
            places.peek()?;
            Some(places.any(|there| places_on(&there, &now).is_some()))
        };
        compared().unwrap_or(true)
    }

    /// The name that a sheet built again gave the wall `face` on a body at the
    /// marker, as `own` tells it; None where the body has the wall by `face`,
    /// or more than one that it may be.
    fn renamed_on(
        &self,
        (body, shape): (BodyUid, &K::Shape),
        own: &OwnNames,
        face: &FaceName,
    ) -> Option<FaceName> {
        if own.is_empty() || has_face(self.kernel(), shape, face) {
            return None;
        }
        match self.wall_names_by(own, body, face).as_slice() {
            [wall] => Some(wall.clone()),
            _ => None,
        }
    }

    /// The bodies at the marker that joins or splits made of others, each with
    /// those ([`BodySteps::made_of`]).
    fn joined_bodies(&self, steps: &BodySteps) -> Vec<(BodyUid, Vec<BodyUid>)> {
        let copies = |at: usize| self.copies_at(at);
        if !steps.joins(&copies) {
            return Vec::new();
        }
        self.bodies()
            .into_iter()
            .map(|body| (body.uid, steps.made_of(body.uid, usize::MAX, &copies)))
            .filter(|(_, of)| !of.is_empty())
            .collect()
    }

    /// Whether the feature at a place of the timeline copies bodies or faces.
    fn copies_at(&self, at: usize) -> bool {
        let entry = self.state.features.get(at);
        entry.is_some_and(|entry| is_copier(&entry.def))
    }

    /// The thread `of` on `face` of `body`, on which its feature cut it, where
    /// a later feature may have closed or cut off an end of the face: a part
    /// of the face is measured on it as it was cut, as on a body that this one
    /// was joined into. So on the bodies `joined`, which others were joined
    /// into since (mitcad#7421, mitcad#7425), and for a straight cosmetic
    /// thread where a feature changed the face on its own body, as an Extrude
    /// that joins or cuts does (mitcad#7427). None elsewhere: the thread is
    /// measured on what is there.
    fn kept_on<'a>(
        &self,
        joined: &HashSet<BodyUid>,
        of: &ThreadOf<'a>,
        body: BodyUid,
        face: &FaceName,
    ) -> Option<ThreadOf<'a>> {
        let joined = joined.contains(&body);
        let part = of.part.is_some() && !of.modeled && !of.tapers;
        if !joined && !(part && self.bodies_set_since(of.by, &[], Some(body))) {
            return None;
        }
        let moved = self.body_history(&of.steps).motion(of.by, body, face);
        if !joined && !self.face_changed(of.by, body, face, moved) {
            return None;
        }
        Some(ThreadOf {
            came: Some(Came { from: body, moved }),
            ..of.clone()
        })
    }

    /// Whether a feature after `by`, none of the copiers of `copies`, set the
    /// body `on`, or any body without one (mitcad#7427).
    fn bodies_set_since(&self, by: FeatureUid, copies: &CopyTrail, on: Option<BodyUid>) -> bool {
        let Some(at) = self.state.position(by) else {
            return false;
        };
        self.result
            .results
            .iter()
            .skip(at + 1)
            .filter(|result| copies.iter().all(|(copier, _)| *copier != result.uid))
            .filter_map(|result| result.output.as_deref())
            .flat_map(|output| output.changes.heads())
            .any(|head| match head {
                ChangeHead::Set(body, _) => on.is_none_or(|on| on == *body),
                ChangeHead::Remove(_) => false,
            })
    }

    /// Whether `face` of `body` has other ends at the marker than the feature
    /// `by` left it with, taken along by `moved` (mitcad#7427); also where the
    /// two cannot be compared, as on a scaled body.
    fn face_changed(
        &self,
        by: FeatureUid,
        body: BodyUid,
        face: &FaceName,
        moved: Option<Transform>,
    ) -> bool {
        let kernel = self.kernel();
        let on = |shape: Option<&K::Shape>| {
            let shape = shape?;
            let found = find_face(kernel, shape, self.cut_walls_on(body), face)?;
            kernel.face_cylinder(shape, &found).ok()
        };
        let same = || {
            let was = carried(&on(self.body_after(by, body))?, &moved?)?;
            let (first, last) = places_on(&was, &on(self.body_shape(body))?)?;
            Some(first.abs() <= NEAR && (last - was.length).abs() <= NEAR)
        };
        same() != Some(true)
    }

    /// The walls of the holes that the Hole feature `hole` drills, one per
    /// point (mitcad#4777: also with a hole on every point of its sketch).
    fn hole_walls(&self, hole: FeatureUid, def: &HoleDef) -> Vec<FaceName> {
        let count = def.count_with(|sketch| match self.feature(sketch).map(|e| &e.def) {
            Some(FeatureDef::Sketch(def)) => Some(def),
            _ => None,
        });
        (0..count).map(|i| hole_face(hole, i, "wall")).collect()
    }

    pub fn threads_json(&self) -> Value {
        self.threads_json_of(false)
    }

    /// The `threads` query; with `cosmetic`, only the threads a view draws
    /// (cosmetic ones): a modelled thread is in the geometry, and measuring
    /// its face (on the body before it, too) is what made the query cost
    /// the window 0.3-0.6 s each time it showed a design with modelled
    /// threads (mitcad#878).
    pub fn threads_json_of(&self, cosmetic: bool) -> Value {
        let listing = Listing {
            cosmetic,
            reach: false,
        };
        Value::Array(self.threads_listed(listing, &mut Vec::new()))
    }

    /// The threads as [`Document::threads_json_of`] lists them. Threads
    /// whose faces are not there any more, and with [`Listing::reach`] the
    /// modelled ones that are there and cannot be measured, go into
    /// `missed`.
    pub(super) fn threads_listed(&self, listing: Listing, missed: &mut Vec<Missed>) -> Vec<Value> {
        (ModelTable::<K>::of().threads_listed)(self, listing, missed)
    }

    /// [`Document::threads_listed`] itself, for the table.
    pub(crate) fn threads_listed_here(
        &self,
        Listing { cosmetic, reach }: Listing,
        missed: &mut Vec<Missed>,
    ) -> Vec<Value> {
        let params = self.parameters();
        let steps = Arc::new(self.body_steps());
        let value = |id: Option<ParamId>| id.and_then(|id| params.value(id));
        let mut threads = Vec::new();
        let ok = |entry: &&FeatureEntry| self.status(entry.uid) == Some(&FeatureStatus::Ok);
        let mut threaded: Vec<(BodyUid, FaceName, FeatureUid)> = self
            .features()
            .filter(ok)
            .filter_map(|entry| match &entry.def {
                FeatureDef::Thread(def) => Some((entry.uid, def)),
                _ => None,
            })
            .flat_map(|(by, def)| {
                def.faces
                    .iter()
                    .map(move |face| (face.body, face.face.clone(), by))
            })
            .collect();
        // Those on the bodies that theirs were joined into (mitcad#7420).
        let before = WallsBefore::default();
        let taken = self.faces_taken(&steps, &before, &threaded);
        threaded.extend(taken.iter().map(TakenFace::threaded));
        let mut copies = Copies {
            by_body: HashMap::new(),
            steps: Arc::clone(&steps),
            threaded,
            before,
        };
        // The bodies that others were joined into.
        let joined: HashSet<BodyUid> = self
            .joined_bodies(&steps)
            .into_iter()
            .map(|(body, _)| body)
            .collect();
        // The faces patterns and mirrors put Thread features on by their
        // places (mitcad#6742).
        let placed: Vec<(FeatureUid, &[PlacedThread])> = self
            .features()
            .filter(ok)
            .filter_map(|entry| {
                let output = self.feature_result(entry.uid)?.output.as_deref()?;
                Some((entry.uid, output.placed_threads.as_slice()))
            })
            .filter(|(_, faces)| !faces.is_empty())
            .collect();
        let put_there: Vec<(BodyUid, FaceName, FeatureUid)> = placed
            .iter()
            .flat_map(|(by, faces)| faces.iter().map(move |p| (p.body, p.face.clone(), *by)))
            .collect();
        let placed_taken = self.faces_taken(&steps, &copies.before, &put_there);
        // The walls of the tapped holes measured below on the bodies that
        // theirs were joined into (mitcad#7421), by their holes.
        let mut drilled: Vec<(BodyUid, FaceName, FeatureUid)> = Vec::new();
        for entry in self.features().filter(ok) {
            let FeatureDef::Hole(def) = &entry.def else {
                continue;
            };
            let thread = def.thread.as_ref();
            let measured = thread.is_some_and(|t| !(t.modeled && (cosmetic || reach)));
            if !measured {
                continue;
            }
            let walls = self.hole_walls(entry.uid, def);
            for body in self.bodies_set_by(entry.uid) {
                drilled.extend(walls.iter().map(|wall| (body, wall.clone(), entry.uid)));
            }
        }
        let mut walls_taken: HashMap<FeatureUid, Vec<TakenFace>> = HashMap::new();
        for there in self.faces_taken(&steps, &copies.before, &drilled) {
            walls_taken.entry(there.by).or_default().push(there);
        }
        for entry in self.features().filter(ok) {
            match &entry.def {
                FeatureDef::Thread(def) => {
                    if cosmetic && def.modeled {
                        continue;
                    }
                    let of = feature_thread(entry, def, params, reach, &steps);
                    // (With the names a later sheet feature gave a cut's
                    // wall, by which copies made after it are named,
                    // mitcad#7450, on a body it was joined into too,
                    // mitcad#7782.)
                    // By the one name each has on its own body too, as a
                    // copy names it (mitcad#7797).
                    let history = self.body_history(&steps);
                    let mut originals: Vec<FaceName> = Vec::new();
                    for face in &def.faces {
                        let own = history.own_on(face.body);
                        originals.push(face.face.clone());
                        originals.extend(self.wall_names_by(&own, face.body, &face.face));
                        originals.push(own.meant(&face.face));
                    }
                    for there in taken.iter().filter(|there| there.by == entry.uid) {
                        match &there.wall {
                            Some(wall) => originals.push(wall.clone()),
                            None => {
                                let own = history.own_on(there.on);
                                originals.extend(self.wall_names_by(&own, there.on, &there.face));
                            }
                        }
                    }
                    let carried = |copies: &[(FeatureUid, String)]| {
                        carry_thread(&self.state, copies, entry.uid)
                    };
                    // A modelled thread for mating ones, with its copies
                    // (mitcad#6703).
                    if def.modeled && reach {
                        // (Its grooves are named after the face it found, a
                        // sketch change's new name too.)
                        let threaded: Vec<FaceName> = def
                            .faces
                            .iter()
                            .map(|face| {
                                self.body_before(entry.uid, face.body)
                                    .and_then(|shape| {
                                        let walls = history.cut_walls_on(face.body);
                                        find_face(self.kernel(), shape, walls, &face.face)
                                    })
                                    .unwrap_or_else(|| face.face.clone())
                            })
                            .collect();
                        threads.extend(self.modeled_threads_json(
                            &of,
                            &threaded,
                            &carried,
                            &mut copies,
                            missed,
                        ));
                        continue;
                    }
                    let first = threads.len();
                    for face in &def.faces {
                        let kept = self.kept_on(&joined, &of, face.body, &face.face);
                        let of = kept.as_ref().unwrap_or(&of);
                        match self.thread_json(of, face.body, &face.face, false) {
                            Some(thread) => threads.push(thread),
                            None => missed.push(Missed {
                                body: face.body,
                                modeled: def.modeled,
                                resized: self.unsuited(of, face.body, &face.face),
                                face: None,
                            }),
                        }
                    }
                    for there in taken.iter().filter(|there| there.by == entry.uid) {
                        self.list_taken(&of, there, None, &mut threads, first, missed);
                    }
                    // A cosmetic thread on the copies of its faces that
                    // carry it (mitcad#2537), as a tapped hole's: those of
                    // a mirror or pattern of the thread feature, or of a
                    // body after it, of a derive or a move that copies
                    // after it (mitcad#6635), of copies of copies. A copy
                    // of the cylinder alone (its feature repeated without
                    // the thread, or copied before it) has none. A modelled
                    // thread's copies are in the geometry, and listed as
                    // before (not at all).
                    if def.modeled {
                        continue;
                    }
                    for body in self.bodies() {
                        threads.extend(self.copies_json(
                            &of,
                            body.uid,
                            &originals,
                            &carried,
                            &mut copies,
                            missed,
                        ));
                    }
                    // On the faces a pattern or mirror of the thread alone
                    // put it on, whose names do not tell of it, and on the
                    // copies of those (mitcad#6742): each once, at the size
                    // the thread has there (mitcad#7129), and not a face a
                    // thread feature threads itself.
                    for (by, faces) in &placed {
                        let of = ThreadOf {
                            by: *by,
                            placed: faces,
                            ..of.clone()
                        };
                        // The faces of each size, with the thread at it.
                        let mut put: Vec<(ThreadScale, ThreadOf<'_>, Vec<FaceName>)> = Vec::new();
                        for PlacedThread {
                            body, face, scale, ..
                        } in faces.iter().filter(|placed| placed.thread == entry.uid)
                        {
                            let own = copies
                                .threaded
                                .iter()
                                .any(|(on, threaded, _)| on == body && overlap(threaded, face));
                            if own || threads[first..].iter().any(|t| is_on(t, *body, face)) {
                                continue;
                            }
                            let at = match put.iter().position(|(own, ..)| own == scale) {
                                Some(at) => at,
                                None => {
                                    let Some(sized) = of.put_at(*scale) else {
                                        missed.push(Missed {
                                            body: *body,
                                            modeled: false,
                                            resized: true,
                                            face: Some(face.clone()),
                                        });
                                        continue;
                                    };
                                    put.push((*scale, sized, Vec::new()));
                                    put.len() - 1
                                }
                            };
                            let (_, sized, on) = &mut put[at];
                            let kept = self.kept_on(&joined, sized, *body, face);
                            let own = kept.as_ref().unwrap_or(sized);
                            match self.thread_json(own, *body, face, false) {
                                Some(thread) => threads.push(thread),
                                None => missed.push(Missed {
                                    body: *body,
                                    modeled: false,
                                    resized: self.unsuited(sized, *body, face),
                                    face: None,
                                }),
                            }
                            for there in placed_taken.iter().filter(|there| {
                                there.by == *by && there.came.from == *body && there.face == *face
                            }) {
                                self.list_taken(sized, there, None, &mut threads, first, missed);
                            }
                            on.push(face.clone());
                        }
                        if put.is_empty() {
                            continue;
                        }
                        let carried = |copies: &[(FeatureUid, String)]| {
                            carry_placed(&self.state, copies, *by)
                        };
                        for body in self.bodies() {
                            for (_, sized, on) in &put {
                                threads.extend(self.copies_json(
                                    sized,
                                    body.uid,
                                    on,
                                    &carried,
                                    &mut copies,
                                    missed,
                                ));
                            }
                        }
                    }
                }
                FeatureDef::Hole(def) => {
                    let Some(thread) = def.thread.as_ref().filter(|t| !(cosmetic && t.modeled))
                    else {
                        continue;
                    };
                    let Some(of) = hole_thread(entry, params, reach, &steps) else {
                        continue;
                    };
                    let walls = self.hole_walls(entry.uid, def);
                    if thread.modeled && reach {
                        threads.extend(self.modeled_threads_json(
                            &of,
                            &walls,
                            &|_: &[(FeatureUid, String)]| true,
                            &mut copies,
                            missed,
                        ));
                        continue;
                    }
                    let first = threads.len();
                    let taken = walls_taken.remove(&entry.uid).unwrap_or_default();
                    let drilled = self.bodies_set_by(entry.uid);
                    for body in self.bodies() {
                        let taken: Vec<&TakenFace> =
                            taken.iter().filter(|there| there.on == body.uid).collect();
                        // (The hole made its walls on this body.)
                        let own = drilled.contains(&body.uid);
                        for wall in &walls {
                            let kept = (own && self.has_drilled(entry.uid, body.uid, wall))
                                .then(|| self.kept_on(&joined, &of, body.uid, wall))
                                .flatten();
                            // (One brought by a join alone is listed below.)
                            if kept.is_some() || !taken.iter().any(|there| there.face == *wall) {
                                let of = kept.as_ref().unwrap_or(&of);
                                match self.thread_json(of, body.uid, wall, false) {
                                    Some(thread) => threads.push(thread),
                                    None if self.unsuited(of, body.uid, wall) => {
                                        missed.push(Missed {
                                            body: body.uid,
                                            modeled: thread.modeled,
                                            resized: true,
                                            face: None,
                                        });
                                    }
                                    None => {}
                                }
                            }
                        }
                        for there in taken {
                            // (From the side the hole started on, which its
                            // wall in a sheet built again does not tell,
                            // mitcad#7790.)
                            let start = self.taken_start(
                                &of,
                                there,
                                (walls.as_slice(), &def.placement),
                                &copies.before,
                            );
                            let start = start.as_ref();
                            self.list_taken(&of, there, start, &mut threads, first, missed);
                        }
                        // A cosmetic tap in a sheet that Unfold or Refold
                        // rebuilt from its material, whose walls are named
                        // by the sheet's curves (mitcad#5764).
                        threads.extend(self.rebuilt_walls_json(
                            &of,
                            body.uid,
                            &walls,
                            &def.placement,
                        ));
                        // A cosmetic tap on the copies of its walls a mirror
                        // or a pattern made (`F7:inst1(F3:hole0.wall)`,
                        // mitcad#2501): the copy is a plain bore, and the
                        // thread is read from the hole, measured on the
                        // copy's own wall. Only the hole makes its walls, so
                        // every copy of them carries its tap. A modelled
                        // thread's copies are in the geometry, and listed as
                        // before (not at all).
                        if thread.modeled {
                            continue;
                        }
                        threads.extend(self.copies_json(
                            &of,
                            body.uid,
                            &walls,
                            &|_: &[(FeatureUid, String)]| true,
                            &mut copies,
                            missed,
                        ));
                    }
                }
                // A gear's threaded bore, cosmetic (mitcad#472).
                FeatureDef::Gear(def) => {
                    let Some(crate::features::gear::Bore::Thread { thread }) = &def.bore else {
                        continue;
                    };
                    let of = ThreadOf {
                        entry,
                        by: entry.uid,
                        placed: &[],
                        size: thread.clone(),
                        data: thread.data().ok(),
                        starts: 1,
                        modeled: false,
                        part: None,
                        chamfer: None,
                        profile: (None, 0.0),
                        pitch_diameter: None,
                        on_input: false,
                        tapers: false,
                        starts_high: false,
                        undercut: None,
                        custom: None,
                        given: None,
                        reach,
                        as_made: false,
                        wall: None,
                        steps: Arc::clone(&steps),
                        stretched: None,
                        came: None,
                        as_cut: false,
                        found: None,
                    };
                    let bore = FaceName::new(entry.uid, "bore", None);
                    for body in self.bodies() {
                        threads.extend(self.thread_json(&of, body.uid, &bore, false));
                    }
                }
                // A pulley's threaded bore and its set screws' tap drills,
                // cosmetic (mitcad#562).
                FeatureDef::Pulley(def) => {
                    let mut faces: Vec<(ThreadSize, FaceName)> = Vec::new();
                    if let Some(crate::features::gear::Bore::Thread { thread }) = &def.bore {
                        faces.push((thread.clone(), FaceName::new(entry.uid, "bore", None)));
                    }
                    if let Some(screws) = &def.set_screws {
                        let count = value(Some(screws.count)).unwrap_or(0.0).round() as u32;
                        for k in 1..=count {
                            faces.push((
                                screws.thread.clone(),
                                FaceName::new(entry.uid, "set_screw", Some(RoleKey::Index(k))),
                            ));
                        }
                    }
                    for (size, face) in faces {
                        let data = size.data().ok();
                        let of = ThreadOf {
                            entry,
                            by: entry.uid,
                            placed: &[],
                            size,
                            data,
                            starts: 1,
                            modeled: false,
                            part: None,
                            chamfer: None,
                            profile: (None, 0.0),
                            pitch_diameter: None,
                            on_input: false,
                            tapers: false,
                            starts_high: false,
                            undercut: None,
                            custom: None,
                            given: None,
                            reach,
                            as_made: false,
                            wall: None,
                            steps: Arc::clone(&steps),
                            stretched: None,
                            came: None,
                            as_cut: false,
                            found: None,
                        };
                        for body in self.bodies() {
                            threads.extend(self.thread_json(&of, body.uid, &face, false));
                        }
                    }
                }
                _ => {}
            }
        }
        // A thread on a body shown flat (mitcad#5757): the view shows the
        // Flat Pattern's developed solid in the folded body's place, so the
        // thread's axis there too (`flat`: its `start` and `end` on the
        // developed solid), or null where the Flat Pattern has no place for
        // it (on a bend, across a panel's edge): drawn nowhere then.
        for thread in &mut threads {
            let read = |key: &str| serde_json::from_value::<[f64; 3]>(thread[key].clone()).ok();
            let (Some(body), Some(from), Some(to), Some(radius)) = (
                thread["body"]
                    .as_str()
                    .and_then(|b| b.parse::<BodyUid>().ok()),
                read("start"),
                read("end"),
                thread["radius"].as_f64(),
            ) else {
                continue;
            };
            // The material around its face: outside a tapped hole's wall,
            // inside a shaft's.
            let ring = if thread["internal"].as_bool().unwrap_or(true) {
                radius * 1.05
            } else {
                radius * 0.95
            };
            let Some(placed) = self.flat_shown_axis(body, from, to, ring) else {
                continue;
            };
            thread["flat"] = match placed {
                Some((start, end)) => json!({"start": start, "end": end}),
                None => Value::Null,
            };
        }
        threads
    }
}

/// What the threads query knows of copied faces (mitcad#2501,
/// mitcad#2537).
struct Copies {
    /// The copied faces of each body, and the faces of copied cones of
    /// cosmetic tapering threads, listed once for every tapped hole and
    /// cosmetic thread feature.
    by_body: HashMap<BodyUid, OnBody>,
    /// What became of the bodies, whose sheets tell what the names mean.
    steps: Arc<BodySteps>,
    /// The faces thread features thread themselves, each with the feature:
    /// a copy among them has the thread its own feature gives it, not the
    /// original's too (a Thread put on a mirrored wall by hand), and so do
    /// the copies of that copy that carry it (mitcad#6635).
    threaded: Vec<(BodyUid, FaceName, FeatureUid)>,
    /// The walls the bodies had before the joins that were asked about.
    before: WallsBefore,
}

impl Copies {
    /// What `body` has of copies, listed once.
    fn on_body<K: Kernel>(&mut self, doc: &Document<K>, body: BodyUid) -> &OnBody {
        let steps = &self.steps;
        self.by_body.entry(body).or_insert_with(|| {
            let own = doc.body_history(steps).own_on(body);
            doc.body_shape(body)
                .map(|shape| copied_faces(doc.kernel(), shape, &own))
                .unwrap_or_default()
        })
    }
}

/// What a body at the marker has of copies ([`copied_faces`]).
#[derive(Default)]
struct OnBody {
    /// Its faces that are copies (mitcad#2501).
    copies: Vec<CopiedFace>,
    /// The faces of a cosmetic tapering thread's cone on a copy of the
    /// thread's face (mitcad#5554), each with the copy of the face it
    /// stands for ([`coned_copy`]).
    cones: Vec<(FaceName, FaceName)>,
    /// The faces of modelled threads' grooves, by their names without any
    /// piece numbers, each with the face it threads: the thread's own or a
    /// copy of it (mitcad#6703).
    grooves: Vec<(FaceName, FaceName)>,
}

/// A face of a body that is a copy.
#[derive(Clone, PartialEq)]
struct CopiedFace {
    /// The copy's name; that of a hole's wall in a sheet with the cut's own
    /// name in it, which the hole or the Thread feature knows it by.
    face: FaceName,
    /// The name the body has it by, where that is another: the original was
    /// copied from a sheet built again, `F8:inst1(F3:sheet_side0(
    /// F4:sheet_curve(0)))`, or the copy was built again itself (mitcad#7797).
    found: Option<FaceName>,
    /// The body's sheet does not tell whether that is a copy of a copy, so the
    /// name it has counts too.
    either: bool,
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait ThreadsLocal<K: Kernel> {
    /// A thread on a face of a body at the marker, if the face is there or
    /// the thread took its place (mitcad#433, a tapped hole's wall
    /// mitcad#436). `copy`: the face is a mirror's or a pattern's copy of
    /// the thread's face (mitcad#2501, mitcad#2537), whose end chamfers the
    /// copy's feature made or copied.
    fn thread_json(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        face: &FaceName,
        copy: bool,
    ) -> Option<Value> {
        self.thread_json_from(of, body, face, copy, None)
    }

    /// [`ThreadsLocal::thread_json`], with the face's cylinder turned so
    /// that its axis starts at the end nearer `start` (where a tapped hole
    /// starts on a sheet rebuilt by Unfold or Refold, mitcad#5764) when
    /// given.
    fn thread_json_from(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        face: &FaceName,
        copy: bool,
        start: Option<&Plane>,
    ) -> Option<Value>;

    /// A plain cosmetic tapped hole's thread on a sheet body that Unfold or
    /// Refold rebuilt from its sheet (mitcad#5764): the rebuilt body names
    /// the hole's walls by the sheet's curves the hole made
    /// (`F4:sheet_side0(F7:sheet_curve(0))`), not as the hole did
    /// (`F7:hole0.wall`), so where none of the hole's `walls` is on `body`
    /// the thread is measured on each of those walls, in the body's own
    /// place (flat where the Unfold laid the panel flat), from the side of
    /// the sheet the hole started on (`placement`). Nothing for a modelled
    /// thread, a tapering one or one with a recess, whose faces the sheet
    /// does not keep.
    fn rebuilt_walls_json(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        walls: &[FaceName],
        placement: &HolePlacement,
    ) -> Vec<Value>;

    /// The plane at the start of the tapped hole whose wall a join took to
    /// `there`, where the sheet there names the wall anew (mitcad#7790): the
    /// start as the join found the hole, taken along. `hole` is the hole's
    /// walls and its placement.
    fn taken_start(
        &self,
        of: &ThreadOf<'_>,
        there: &TakenFace,
        hole: (&[FaceName], &HolePlacement),
        before: &WallsBefore,
    ) -> Option<Plane>;

    /// The plane at the start of the copy that `copies` name, outermost first,
    /// of a tapped hole's wall `original`, which `body` has under the sheet's
    /// name `found` (mitcad#7797): the start as the hole was drilled, taken
    /// along by the copiers and with the bodies; where a fold took the wall
    /// elsewhere since, that side of the sheet
    /// ([`ThreadsLocal::hole_start_side`]). None for a Thread feature's.
    fn copied_start(
        &self,
        of: &ThreadOf<'_>,
        there: (BodyUid, &FaceName),
        copy: (&FaceName, &CopyTrail),
        before: &WallsBefore,
    ) -> Option<Plane>;

    /// The side of the sheet a tapped hole started on, for its wall
    /// `rebuilt` on the body and shape `on`, as it is at the marker or was before
    /// a join (mitcad#5764): the face the hole was placed on when the shape
    /// has it, else the front or back of the wall's panel the hole's start lay
    /// on as the hole left the body `drilled`, which is that body or the one
    /// it was copied from.
    fn hole_start_side(
        &self,
        of: &ThreadOf<'_>,
        drilled: BodyUid,
        on: (BodyUid, &K::Shape),
        walls: &[FaceName],
        placement: &HolePlacement,
        rebuilt: &FaceName,
    ) -> Option<Plane>;

    /// Where the tapped hole `of` started its wall `wall` on `body`, and the
    /// direction from there into the material.
    fn drilled_start(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        wall: &FaceName,
    ) -> Option<([f64; 3], [f64; 3])>;

    /// A cosmetic thread on the copies of its faces `originals` on `body`
    /// that a mirror, a pattern, a derive or a move made
    /// (`F7:inst1(F3:hole0.wall)`, copies of copies inside), each measured
    /// on the copy itself (mitcad#2501, mitcad#2537): those whose copies
    /// (outermost first, each by its copying feature and its role)
    /// `carried` accepts, and not those a thread feature threads itself or
    /// that are copies of such a one with its thread. Each at the size and
    /// with the values the copy was built with ([`copy_thread`]). A straight
    /// one on a part of its face is where it was cut, less its undercut and
    /// what later features closed or cut off of the copy, once for each body
    /// that a join brought a piece of the copy from
    /// ([`Document::copies_as_cut`], mitcad#7425, mitcad#7427). Scaled copies
    /// that no size of the thread suits go into `missed`.
    fn copies_json(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        originals: &[FaceName],
        carried: &dyn Fn(&CopyTrail) -> bool,
        known: &mut Copies,
        missed: &mut Vec<Missed>,
    ) -> Vec<Value>;

    /// A modelled thread on its faces `originals` and on their copies a
    /// mirror, a pattern, a derive or a move made (mitcad#6703), found by the
    /// faces of their grooves on the bodies at the marker: each measured
    /// where its feature made it, on the body `made_on`, a copy (`copy`: the
    /// copy of its face) there too. Features after that one may have moved,
    /// scaled, copied, joined or cut it: `moved` is what its wall's history
    /// tells of that ([`crate::body_history::BodyHistory::ways`],
    /// mitcad#7416), null where a feature kept no motion, not there where the
    /// history does not tell the body it was made on
    /// ([`Document::mating_threads_on`] takes it there). One for each body
    /// that a join brought a piece of the wall from. Copies of another size,
    /// and threads that cannot be measured, go into `missed`.
    fn modeled_threads_json(
        &self,
        of: &ThreadOf<'_>,
        originals: &[FaceName],
        carried: &dyn Fn(&CopyTrail) -> bool,
        known: &mut Copies,
        missed: &mut Vec<Missed>,
    ) -> Vec<Value>;

    /// Lists the thread `of` on the face `there` that a join or a split took
    /// to another body (mitcad#7420), at the size its scales since gave it,
    /// unless one of the `threads` from `first` on, its feature's, is there: a
    /// face of one name that two joined bodies had is one. Into `missed` where
    /// they left it without a size or not round. Where the join closed all of
    /// it the body has nothing of it, which is not told. `start`: as
    /// [`ThreadsLocal::thread_json_from`] takes it.
    fn list_taken(
        &self,
        of: &ThreadOf<'_>,
        there: &TakenFace,
        start: Option<&Plane>,
        threads: &mut Vec<Value>,
        first: usize,
        missed: &mut Vec<Missed>,
    );

    /// Whether the tapped hole `hole` left its `wall`, or what its thread made
    /// of it, on `body`.
    fn has_drilled(&self, hole: FeatureUid, body: BodyUid, wall: &FaceName) -> bool;

    /// What the scales among what `face` was moved by since the feature `by`
    /// threaded it made of it (mitcad#7420). None where they left it not
    /// round, or one of the features kept no motion.
    fn stretch_moved(
        &self,
        of: &ThreadOf<'_>,
        by: FeatureUid,
        face: &FaceName,
        moved: (Option<Transform>, bool),
    ) -> Option<BodyStretch>;

    /// Whether the thread of `face` is on `body` and has no size there: a
    /// scale of the body left its face not round, or no size of its series
    /// is that small (mitcad#7249).
    fn unsuited(&self, of: &ThreadOf<'_>, body: BodyUid, face: &FaceName) -> bool;

    /// Where the face `face` of `body`, which others were joined into, came
    /// from since the Thread feature or the pattern `of.by` threaded a part of
    /// it (mitcad#7420): that part is measured from the ends the face had then,
    /// as the join may have closed one. `body` itself where it was threaded
    /// there. None for a thread that is measured otherwise. What
    /// [`ThreadOf::came`] is where the one who asks does not tell it.
    fn came_with_join(&self, of: &ThreadOf<'_>, body: BodyUid, face: &FaceName) -> Option<Came>;

    /// The body a thread is measured on ([`ThreadOf::as_made`]).
    fn measured_on(&self, of: &ThreadOf<'_>, body: BodyUid) -> Option<&K::Shape>;

    /// The face `face` of `body` that the thread feature or the pattern `of.by`
    /// threaded, as it was before that, with its cylinder; a tapped hole's wall
    /// as the hole left it, or measured it before a thread that took of it
    /// (mitcad#7421).
    fn face_threaded(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        face: &FaceName,
    ) -> Option<(FaceName, Option<Cylinder>)>;

    /// The face a modelled thread is on as it was before the thread, with
    /// its cylinder, while the faces the thread made from it are on the
    /// body at the marker; and for a tapped hole's wall, whether the hole
    /// starts at the high end of the cylinder's axis (mitcad#5137). The
    /// cylinder is where the face was then, as large as it was.
    fn face_before(&self, of: &ThreadOf<'_>, body: BodyUid, face: &FaceName) -> Option<FaceBefore>;

    /// A tapped hole's wall as the hole kept it on another body, which was
    /// joined to `body` since (mitcad#7252).
    fn joined_wall(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        face: &FaceName,
    ) -> Option<&ThreadedWall>;

    /// Where the cone of a cosmetic tapering thread on `copy`, a mirror's or
    /// a pattern's copy on `body` of its face `original`, was cut, from the
    /// name `cone` the cone has on `body` (mitcad#6736).
    ///
    /// The copy and the face the cone was cut into are compared as both are
    /// at the marker: each with what its own bodies were scaled by since
    /// ([`ConeCut::stretch`], [`CutThere::stretch`], mitcad#7249).
    fn cone_cut(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        copy: &FaceName,
        cone: Option<&FaceName>,
        original: &FaceName,
        before: &WallsBefore,
    ) -> Option<ConeCut>;

    /// The entry of the thread `of` measured where its cone was cut, on
    /// `body`; `of` says that it is to be as long as it was cut
    /// ([`ThreadOf::as_cut`]).
    fn cut_json(&self, of: &ThreadOf<'_>, body: BodyUid, cut: &ConeCut) -> Option<Value>;

    /// The thread `of` where its cone was cut, as it is on `body`: on the body
    /// it was cut on, or one that was joined into (mitcad#7421).
    fn cut_there(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        cut: &ConeCut,
        before: &WallsBefore,
    ) -> Option<CutThere>;

    /// The face `face` as the feature of the thread `of` found it, or the hole
    /// measured it, from whichever body has its thread, also one that its own
    /// was joined into (mitcad#7421).
    fn wall_threaded(
        &self,
        of: &ThreadOf<'_>,
        face: &FaceName,
        before: &WallsBefore,
    ) -> Option<Cylinder>;

    /// A cosmetic tapering thread on `copy`, a mirror's or a pattern's copy
    /// on `body` of its face `original` (mitcad#5546): the span on the cone
    /// as it was cut ([`ConeCut`]), carried over to the copy. The cone took
    /// both faces along the thread's part, and the copy is the face the
    /// cone was cut into moved, mirrored or scaled (mitcad#6730), so what is
    /// left of the copy at the marker is the image of what is left of that
    /// face, its cylinder's axis the image of that one's: each point of the
    /// span keeps its place along that axis. Where what is left of the two is
    /// not alike, as a join closed some of one (mitcad#7421), or nothing is left
    /// of that face, the span goes by the cones instead
    /// ([`ThreadsLocal::whole_coned_copy`]); so it does first where a feature
    /// set a body since, as what is left of two walls may be as long and not
    /// lie alike (mitcad#7638). None when either is not at the marker, or they
    /// are no images of each other. `threads` as there; with `copy` its cone,
    /// by its name without piece numbers, and `original`.
    fn coned_copy_span(
        &self,
        threads: (&ThreadOf<'_>, &ThreadOf<'_>),
        body: BodyUid,
        copy: (&FaceName, Option<&FaceName>, &FaceName),
        before: &WallsBefore,
    ) -> Option<Span>;

    /// A cosmetic tapering thread over the whole of its face `original`,
    /// on `copy`, a mirror's or a pattern's copy of that face on `body` of
    /// which only the copy of the thread's cone is at the marker, its face
    /// `cone` (mitcad#5554): the cone is wider than the face all along, so
    /// it took all of it, on the copy too. `threads`: the thread, and the
    /// thread at the size of the copy. The entry is the latter's, named by
    /// the copy, with the `start` and `end` of the cone as it was cut
    /// ([`ConeCut`]) carried over through the cones: the copy's cone is the
    /// image of that one, apex and axis (where the radius grows) alike, so
    /// each point of the span keeps its distance from the apex along the
    /// axis, times what the copy was scaled by (mitcad#6736). None when
    /// either cone is not at the marker or not a cone, or the two are no
    /// images of each other (another angle).
    fn whole_coned_copy(
        &self,
        threads: (&ThreadOf<'_>, &ThreadOf<'_>),
        body: BodyUid,
        copy: &FaceName,
        cone: &FaceName,
        original: &FaceName,
        before: &WallsBefore,
    ) -> Option<Value>;
}

/// A thread where its cone was cut, on a body at the marker
/// ([`ThreadsLocal::cut_there`]).
struct CutThere {
    /// Its entry.
    thread: Value,
    /// The body it was cut on, where that was joined into this one.
    came: Option<Came>,
    /// What the face the cone was cut into was scaled by since.
    stretch: BodyStretch,
}

/// Where a tapering thread's `start` and `end` lie, and its
/// `taper_from_end`.
struct Span {
    start: [f64; 3],
    end: [f64; 3],
    from_end: Option<Value>,
}

impl Span {
    /// The span of a listed thread.
    fn of(thread: &Value) -> Option<Self> {
        let point = |key: &str| serde_json::from_value(thread[key].clone()).ok();
        Some(Self {
            start: point("start")?,
            end: point("end")?,
            from_end: thread.get("taper_from_end").cloned(),
        })
    }

    /// The span with its points where `carried` takes them.
    fn carried(&self, carried: impl Fn([f64; 3]) -> [f64; 3]) -> Self {
        Self {
            start: carried(self.start),
            end: carried(self.end),
            from_end: self.from_end.clone(),
        }
    }

    /// Gives it to a listed thread. (A tapering thread has no end chamfers
    /// to reach over, mitcad#6575.)
    fn give(self, thread: &mut Value) {
        for (key, point) in [
            ("start", self.start),
            ("end", self.end),
            ("reach_start", self.start),
            ("reach_end", self.end),
        ] {
            if key.starts_with("reach") && thread.get(key).is_none() {
                continue;
            }
            thread[key] = json!(point);
        }
        if let Some(from_end) = self.from_end {
            thread["taper_from_end"] = from_end;
        }
    }
}

/// Where the cone of a cosmetic tapering thread on a copy of its face was
/// cut (mitcad#6736): into the thread's own face, or, where a pattern or
/// mirror repeated the thread, into a copy of it. A copy of a hole that a
/// Size per Step or a table's row built again in another size is no image
/// of the original, so the thread is measured on that copy as it was before
/// the cone, which the pattern kept ([`Document::threaded_wall`]).
struct ConeCut {
    /// The face the cone was cut into: the original, or a copy of another
    /// size.
    face: FaceName,
    /// The cone as it was cut.
    cone: FaceName,
    /// The body of that copy; None for the original, on whichever has it.
    body: Option<BodyUid>,
    /// That copy as it was before the cone. None for the original, which
    /// [`ThreadsLocal::face_before`] finds.
    wall: Option<CutWall>,
    /// The thread's part on that copy (mitcad#6741: scaled with a copy
    /// scaled whole); the thread's own for the original.
    part: Part,
    /// What the cone on the copy was scaled by since it was cut, by the
    /// copiers and with its bodies; None where that left it not round.
    stretch: Option<BodyStretch>,
}

/// A face as it was before a thread ([`ThreadsLocal::face_before`]): its
/// name, its cylinder, and for a tapped hole's wall whether the hole starts
/// at the high end of the cylinder's axis.
type FaceBefore = (FaceName, Option<Cylinder>, Option<bool>);

impl<K: Kernel> ThreadsLocal<K> for Document<K> {
    fn copies_json(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        originals: &[FaceName],
        carried: &dyn Fn(&CopyTrail) -> bool,
        known: &mut Copies,
        missed: &mut Vec<Missed>,
    ) -> Vec<Value> {
        let unsuited = |copy: &FaceName| Missed {
            body,
            modeled: of.modeled,
            resized: true,
            face: Some(copy.clone()),
        };
        known.on_body(self, body);
        let Copies {
            by_body,
            threaded,
            before,
            ..
        } = &*known;
        let Some(on) = by_body.get(&body) else {
            return Vec::new();
        };
        let own = |copy: &FaceName| {
            threaded
                .iter()
                .any(|(on, face, _)| *on == body && same_face(face, copy))
        };
        // The face among `originals` that `copy` is a carried copy of, and
        // the copies that took it there: with no copy on the way that a
        // thread feature threads itself and whose thread the copies of it
        // carry (mitcad#6635). (`between`'s copies are the outermost ones of
        // `copies`, as many as it names.)
        let copied_from = |copy: &FaceName| {
            originals.iter().find_map(|original| {
                let copies = copies_between(copy, original).filter(|copies| carried(copies))?;
                let taken = between(copy, original).iter().any(|(face, by)| {
                    threaded.iter().any(|(_, own, thread)| {
                        same_face(own, face)
                            && carry_thread(&self.state, &copies[..by.len()], *thread)
                    })
                });
                (!taken).then_some((original, copies))
            })
        };
        let mut listed: Vec<Value> = on
            .copies
            .iter()
            .filter(|copy| !(own(&copy.face) || copy.found.as_ref().is_some_and(own)))
            .flat_map(|there| {
                let CopiedFace {
                    face,
                    found,
                    either,
                } = there;
                let as_named = found.as_ref().filter(|_| *either);
                let known = copied_from(face).map(|from| (face, from));
                let known = known.or_else(|| Some((as_named?, copied_from(as_named?)?)));
                let Some((copy, (original, copies))) = known else {
                    return Vec::new();
                };
                // (The sheet keeps no faces of a hole's other threads,
                // `rebuilt_walls_json`.)
                if found.is_some() && !(of.on_input || of.is_plain_cosmetic()) {
                    return Vec::new();
                }
                let Some(sized) = copy_thread(self, of, body, &copies, original) else {
                    missed.push(unsuited(copy));
                    return Vec::new();
                };
                let sized = ThreadOf {
                    found: found.clone(),
                    ..sized
                };
                // (Without an undercut, and with nothing changed since, what
                // is there is the face as it was cut.)
                let as_cut = if !of.tapers
                    && sized.part.is_some()
                    && (sized.undercut.is_some() || self.bodies_set_since(of.by, &copies, None))
                {
                    self.copies_as_cut((of, &sized), body, (copy, original), &copies, before)
                } else {
                    Vec::new()
                };
                if !as_cut.is_empty() {
                    let mut there: Vec<Value> = Vec::new();
                    for cut in &as_cut {
                        let stretched = cut.stretched.unwrap_or(BodyStretch::NONE);
                        if cut.at_size(stretched).is_none() {
                            missed.push(unsuited(copy));
                            continue;
                        }
                        // (None where nothing is left of it.)
                        if let Some(thread) = self.thread_json(cut, body, copy, true)
                            && !there.iter().any(|own| covers(own, &thread))
                        {
                            there.push(thread);
                        }
                    }
                    return there;
                }
                // (From the side the hole started on, which a wall named by
                // the sheet does not tell.)
                let start = found.as_ref().and_then(|found| {
                    self.copied_start(of, (body, found), (original, copies.as_slice()), before)
                });
                let thread = self.thread_json_from(&sized, body, copy, true, start.as_ref());
                let Some(thread) = thread else {
                    return Vec::new();
                };
                // A cosmetic tapering thread's cone takes the copy's face
                // along the thread's part too (mitcad#5546): what is left
                // of it lies past the cone, so the copy has the span of the
                // cone as it was cut, carried over to it, less what later
                // features took of the copy's (mitcad#7638).
                if of.tapers && !of.modeled {
                    let whole = unsplit(copy);
                    let names = made_on_copy(of.by, TAPER, &whole);
                    let cone = on.cones.iter().find_map(|(cone, threaded)| {
                        (*threaded == whole && names.contains(cone)).then_some(cone)
                    });
                    let left = self.coned_copy_json(
                        (of, &sized),
                        body,
                        (copy, cone, original),
                        &copies,
                        Some(thread),
                        before,
                    );
                    return left.into_iter().collect();
                }
                vec![thread]
            })
            .collect();
        // A cosmetic tapering thread over the whole face (mitcad#5554):
        // its cone is wider than the face all along and takes all of it,
        // on the copy too, so no copy of the face is at the marker, only
        // the copy of the cone (`F7:inst1(F4:thread_taper(F3:hole0.wall))`
        // where the cone itself was copied, `F7:thread_taper(F7:inst1(F3:
        // hole0.wall))` where the mirror or pattern repeated the thread on
        // the copy of the face). Each such copy, once, unless the copy of
        // the face is at the marker (listed above).
        if of.tapers && !of.modeled {
            let mut seen: Vec<&FaceName> = Vec::new();
            for (cone, copy) in &on.cones {
                if seen.iter().any(|s| same_face(s, copy))
                    || on.copies.iter().any(|c| same_face(&c.face, copy))
                    || own(copy)
                    || !made_on_copy(of.by, TAPER, copy)
                        .iter()
                        .any(|name| same_face(name, cone))
                {
                    continue;
                }
                let Some((original, copies)) = copied_from(copy) else {
                    continue;
                };
                seen.push(copy);
                let Some(sized) = copy_thread(self, of, body, &copies, original) else {
                    missed.push(unsuited(copy));
                    continue;
                };
                listed.extend(self.coned_copy_json(
                    (of, &sized),
                    body,
                    (copy, Some(cone), original),
                    &copies,
                    None,
                    before,
                ));
            }
        }
        listed
    }

    fn modeled_threads_json(
        &self,
        of: &ThreadOf<'_>,
        originals: &[FaceName],
        carried: &dyn Fn(&CopyTrail) -> bool,
        known: &mut Copies,
        missed: &mut Vec<Missed>,
    ) -> Vec<Value> {
        let feature = of.entry.uid;
        let made = ThreadOf {
            as_made: true,
            ..of.clone()
        };
        let history = self.body_history(&of.steps);
        // Each original on the bodies the feature made it on, measured once.
        let mut sources: HashMap<(usize, BodyUid), Option<Value>> = HashMap::new();
        let mut listed = Vec::new();
        for body in self.bodies() {
            let body = body.uid;
            known.on_body(self, body);
            let Copies {
                by_body, before, ..
            } = &*known;
            let Some(on) = by_body.get(&body) else {
                continue;
            };
            let mut seen: Vec<&FaceName> = Vec::new();
            for (groove, face) in &on.grooves {
                if seen.contains(&face) || !groove_names(feature, face).contains(groove) {
                    continue;
                }
                seen.push(face);
                // (Several where it threads pieces of one face.)
                for (place, original) in originals.iter().enumerate() {
                    let copy = !same_face(face, original);
                    let copies = copies_between(face, original).filter(|by| carried(by));
                    if copy && copies.is_none() {
                        continue;
                    }
                    let resized = copies.iter().flatten().any(|(copier, role)| {
                        let factor = self.copy_scale(*copier, role).unwrap_or(1.0);
                        (factor - 1.0).abs() > UNSCALED
                    });
                    if resized {
                        missed.push(Missed {
                            body,
                            modeled: true,
                            resized,
                            face: Some(face.clone()),
                        });
                        continue;
                    }
                    let mut made_on = |uid: BodyUid| -> Option<Value> {
                        let source = sources.entry((place, uid)).or_insert_with(|| {
                            // (Without a cylinder to measure it on it has no
                            // ends.)
                            let mut thread = self
                                .thread_json(&made, uid, original, false)
                                .filter(|thread| thread["end"].is_array())?;
                            thread["made_on"] = json!(uid);
                            thread["face"] = json!(original);
                            Some(thread)
                        });
                        source.clone()
                    };
                    let by = copies.as_deref().unwrap_or_default();
                    let ways = history.ways(feature, body, by, original, before);
                    let mut there: Vec<Value> = ways
                        .iter()
                        .filter_map(|way| {
                            let mut thread = made_on(way.body)?;
                            thread["moved"] = json!(way.moved);
                            Some(thread)
                        })
                        .collect();
                    if there.is_empty() {
                        let mut bodies = self.bodies_set_by(feature).into_iter();
                        there.extend(bodies.find_map(&mut made_on));
                    }
                    if there.is_empty() {
                        missed.push(Missed {
                            body,
                            modeled: true,
                            resized: false,
                            face: None,
                        });
                    }
                    for mut thread in there {
                        thread["body"] = json!(body);
                        if copy {
                            thread["copy"] = json!(face);
                        }
                        listed.push(thread);
                    }
                }
            }
        }
        listed
    }

    fn list_taken(
        &self,
        of: &ThreadOf<'_>,
        there: &TakenFace,
        start: Option<&Plane>,
        threads: &mut Vec<Value>,
        first: usize,
        missed: &mut Vec<Missed>,
    ) {
        let moved = (there.came.moved, there.scaled);
        let stretched = self.stretch_moved(of, there.by, &there.face, moved);
        let Some(stretched) = stretched.filter(|by| of.at_size(*by).is_some()) else {
            missed.push(Missed {
                body: there.on,
                modeled: of.modeled,
                resized: true,
                face: None,
            });
            return;
        };
        let of = ThreadOf {
            stretched: Some(stretched),
            came: Some(there.came),
            // (The sheet keeps no faces of a hole's other threads,
            // `rebuilt_walls_json`.)
            found: there
                .wall
                .clone()
                .filter(|_| of.on_input || of.is_plain_cosmetic()),
            ..of.clone()
        };
        if let Some(thread) = self.thread_json_from(&of, there.on, &there.face, false, start)
            && !threads[first..].iter().any(|own| covers(own, &thread))
        {
            threads.push(thread);
        }
    }

    fn has_drilled(&self, hole: FeatureUid, body: BodyUid, wall: &FaceName) -> bool {
        self.body_after(hole, body)
            .is_some_and(|made| is_left(self.kernel(), made, self.cut_walls_on(body), hole, wall))
    }

    fn stretch_moved(
        &self,
        of: &ThreadOf<'_>,
        by: FeatureUid,
        face: &FaceName,
        (moved, scaled): (Option<Transform>, bool),
    ) -> Option<BodyStretch> {
        if !scaled {
            return Some(BodyStretch::NONE);
        }
        let axis = || self.body_history(&of.steps).made_axis(by, face);
        let (across, along) = CopiedHole::moved_whole(moved?).stretch(axis)?;
        Some(BodyStretch { across, along })
    }

    fn unsuited(&self, of: &ThreadOf<'_>, body: BodyUid, face: &FaceName) -> bool {
        if !of.steps.scales() {
            return false;
        }
        let there = self.body_shape(body).is_some_and(|shape| {
            is_left(self.kernel(), shape, self.cut_walls_on(body), of.by, face)
        });
        there
            && self
                .body_history(&of.steps)
                .in_place(of.cut_by(), body, &[], face)
                .and_then(|stretched| of.at_size(stretched))
                .is_none()
    }

    fn came_with_join(&self, of: &ThreadOf<'_>, body: BodyUid, face: &FaceName) -> Option<Came> {
        // (A modelled one for mating threads is measured on the face as it
        // was in any case.)
        let exact = of.reach && of.modeled;
        if !of.on_input || of.as_made || of.wall.is_some() || of.part.is_none() || exact {
            return None;
        }
        let copies = |at: usize| {
            let entry = self.state.features.get(at);
            entry.is_some_and(|entry| is_copier(&entry.def))
        };
        if of.steps.made_of(body, usize::MAX, &copies).is_empty() {
            return None;
        }
        let mut threaded: Vec<BodyUid> = match &of.entry.def {
            _ if !of.placed.is_empty() => {
                let placed = of.placed.iter();
                let placed = placed.filter(|p| p.thread == of.entry.uid && p.face == *face);
                placed.map(|p| p.body).collect()
            }
            FeatureDef::Thread(def) => {
                let faces = def.faces.iter().filter(|on| on.face == *face);
                faces.map(|on| on.body).collect()
            }
            _ => return None,
        };
        threaded.sort_by_key(|from| *from != body);
        let kernel = self.kernel();
        let history = self.body_history(&of.steps);
        let before = WallsBefore::default();
        threaded.into_iter().find_map(|from| {
            // (A sketch change's new name too.)
            let face = self
                .body_before(of.by, from)
                .and_then(|shape| find_face(kernel, shape, history.cut_walls_on(from), face))
                .unwrap_or_else(|| face.clone());
            let ways = history.ways(of.by, body, &[], &face, &before);
            let way = ways.into_iter().find(|way| way.body == from)?;
            Some(Came {
                from,
                moved: way.moved,
            })
        })
    }

    fn measured_on(&self, of: &ThreadOf<'_>, body: BodyUid) -> Option<&K::Shape> {
        if of.as_made {
            self.body_after(of.entry.uid, body)
        } else {
            self.body_shape(body)
        }
    }

    fn cone_cut(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        copy: &FaceName,
        cone: Option<&FaceName>,
        original: &FaceName,
        before: &WallsBefore,
    ) -> Option<ConeCut> {
        let kernel = self.kernel();
        let history = self.body_history(&of.steps);
        let copies = copies_between(copy, original)?;
        let on_original = |stretch: Option<BodyStretch>| ConeCut {
            face: original.clone(),
            cone: derived(of.by, TAPER, original),
            body: None,
            wall: None,
            part: of.part,
            stretch,
        };
        // What the copy `built` was scaled by since the feature `by` cut the
        // thread into `face`, of which `since` made it.
        let stretch = |built: &CopiedHole,
                       by: FeatureUid,
                       since: &CopyTrail,
                       face: &FaceName,
                       cone: &FaceName| {
            let (across, along) = built.stretch(|| {
                history
                    .made_axis(by, face)
                    .or_else(|| axis_of(self, face, cone))
            })?;
            let in_place = history.in_place(by, body, since, face)?;
            Some(BodyStretch {
                across: across * in_place.across,
                along: along * in_place.along,
            })
        };
        // (No cone on the copy: it lies off the face, and the face is whole.)
        let Some(cone) = cone else {
            let built = copy_built(self, of, &copies, original);
            let cone = derived(of.by, TAPER, original);
            return Some(on_original(stretch(
                &built, of.by, &copies, original, &cone,
            )));
        };
        // The cone as it was cut, and the copies made of it since.
        let mut cut = cone;
        while let Some(inner) = copied(cut) {
            cut = inner;
        }
        let since = copies_between(cone, cut).unwrap_or_default();
        let face = made_from(cut, &[TAPER])?;
        let again = unsplit(face) != unsplit(original);
        let by = if again { face.feature } else { of.by };
        let stretch = stretch(&self.copied_whole(&since), by, &since, face, cut);
        if again {
            // Cut again into a copy of the face: where that is of the
            // original's size, the thread is the image of the original's
            // too.
            let bodies = self.bodies();
            let kept = bodies
                .iter()
                .filter(|b| !since.is_empty() || b.uid == body)
                .find_map(|b| {
                    if let Some(wall) = cut_wall(self, b.uid, face) {
                        return Some((b, wall, history.motion(by, b.uid, face)));
                    }
                    // On a body that the copy's was joined into (mitcad#7421).
                    taper_cone(kernel, b.shape, cut)?;
                    let ways = history.ways(by, b.uid, &[], face, before);
                    ways.iter()
                        .find_map(|way| Some((b, cut_wall(self, way.body, face)?, way.moved)))
                })
                .filter(|(_, wall, _)| {
                    let was = self.wall_threaded(of, original, before);
                    let alike = was.is_some_and(|was| {
                        (was.length - wall.length).abs() <= SAME_SIZE
                            && (was.radius - wall.radius).abs() <= SAME_SIZE
                    });
                    !alike
                });
            if let Some((on, wall, moved)) = kept {
                // Which end it starts at shows on its cone: an internal
                // thread narrows from there, an external one widens.
                let along = moved.map_or(wall.axis.direction, |moved| {
                    moved.apply_vector(wall.axis.direction)
                });
                let high = taper_cone(kernel, on.shape, cut).map_or(of.starts_high, |cone| {
                    (mitcad_vec3::dot(cone.axis, along) > 0.0) == cone.internal
                });
                let part = copies_between(face, original)
                    .and_then(|made| copy_as_built(self, of, &made, original))
                    .map_or(of.part, |sized| sized.part);
                return Some(ConeCut {
                    part,
                    face: face.clone(),
                    cone: cut.clone(),
                    body: Some(on.uid),
                    wall: Some(CutWall {
                        cylinder: wall,
                        high,
                        by,
                    }),
                    stretch,
                });
            }
        }
        Some(on_original(stretch))
    }

    fn cut_json(&self, of: &ThreadOf<'_>, body: BodyUid, cut: &ConeCut) -> Option<Value> {
        match cut.wall {
            None => self.thread_json(of, body, &cut.face, false),
            wall => {
                let of = ThreadOf {
                    wall,
                    part: cut.part,
                    ..of.clone()
                };
                self.thread_json(&of, body, &cut.face, true)
            }
        }
    }

    fn cut_there(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        cut: &ConeCut,
        before: &WallsBefore,
    ) -> Option<CutThere> {
        let by = cut.wall.map_or(of.by, |wall| wall.by);
        let history = self.body_history(&of.steps);
        let on = |way: &Way| {
            let (came, stretch) = if way.body == body {
                (None, history.in_place(by, body, &[], &cut.face)?)
            } else {
                let came = Came {
                    from: way.body,
                    moved: way.moved,
                };
                let moved = (way.moved, way.scaled);
                (Some(came), self.stretch_moved(of, by, &cut.face, moved)?)
            };
            let of = ThreadOf {
                stretched: Some(stretch),
                came,
                as_cut: true,
                ..of.clone()
            };
            Some(CutThere {
                thread: self.cut_json(&of, body, cut)?,
                came,
                stretch,
            })
        };
        let ways = history.ways(by, body, &[], &cut.face, before);
        ways.iter().find_map(on)
    }

    fn wall_threaded(
        &self,
        of: &ThreadOf<'_>,
        face: &FaceName,
        before: &WallsBefore,
    ) -> Option<Cylinder> {
        let bodies = self.bodies();
        let own = bodies
            .iter()
            .find_map(|b| self.face_before(of, b.uid, face)?.1);
        own.or_else(|| {
            let history = self.body_history(&of.steps);
            bodies
                .iter()
                .filter(|b| {
                    let walls = history.cut_walls_on(b.uid);
                    is_left(self.kernel(), b.shape, walls, of.by, face)
                })
                .find_map(|b| {
                    let ways = history.ways(of.by, b.uid, &[], face, before);
                    ways.iter().find_map(|way| {
                        let of = ThreadOf {
                            came: Some(Came {
                                from: way.body,
                                moved: way.moved,
                            }),
                            ..of.clone()
                        };
                        self.face_before(&of, b.uid, face)?.1
                    })
                })
        })
    }

    fn whole_coned_copy(
        &self,
        (of, sized): (&ThreadOf<'_>, &ThreadOf<'_>),
        body: BodyUid,
        copy: &FaceName,
        cone: &FaceName,
        original: &FaceName,
        before: &WallsBefore,
    ) -> Option<Value> {
        use mitcad_vec3::{add_scaled, dot, sub, unit};
        let kernel = self.kernel();
        let cut = self.cone_cut(of, body, copy, Some(cone), original, before)?;
        let there = cut.stretch?;
        // The thread measured on the face its cone was cut into, as that was
        // before the thread (mitcad#5137), and that cone at the marker.
        let (on, own, from) = self
            .bodies()
            .into_iter()
            .filter(|b| cut.body.is_none_or(|on| on == b.uid))
            .find_map(|b| {
                let from = taper_cone(kernel, b.shape, &cut.cone)?;
                Some((b.uid, self.cut_there(of, b.uid, &cut, before)?, from))
            })?;
        let (here, came, own) = (own.stretch, own.came, own.thread);
        let to = taper_cone(kernel, self.body_shape(body)?, cone)?;
        // How much larger the copy is than what it is compared with.
        let across = there.across / here.across;
        let stretched = there.along / here.along;
        // The copy is that cone moved, mirrored or scaled: the same angle
        // (another where it was scaled more across than along), the material
        // on the same side.
        const SAME: f64 = 1e-6;
        let angle = if across == stretched {
            from.half_angle
        } else {
            (from.half_angle.tan() * across / stretched).atan()
        };
        if (to.half_angle - angle).abs() > SAME || to.internal != from.internal {
            return None;
        }
        let (apex, along) = (from.apex, unit(from.axis)?);
        let (image, onto) = (to.apex, unit(to.axis)?);
        let span = Span::of(&own)?
            .carried(|p| add_scaled(image, onto, dot(sub(p, apex), along) * stretched));
        // The rest of the entry at the size of the copy.
        let sized = ThreadOf {
            came,
            as_cut: true,
            ..sized.clone()
        };
        let mut thread = self.cut_json(&sized, on, &cut)?;
        if let Some(radius) = own["radius"].as_f64() {
            thread["radius"] = json!(radius * across);
        }
        thread["body"] = json!(body);
        thread["face"] = json!(copy);
        span.give(&mut thread);
        if of.reach {
            thread["cone"] = json!(cone);
        }
        Some(thread)
    }

    fn coned_copy_span(
        &self,
        (of, sized): (&ThreadOf<'_>, &ThreadOf<'_>),
        body: BodyUid,
        copy: (&FaceName, Option<&FaceName>, &FaceName),
        before: &WallsBefore,
    ) -> Option<Span> {
        use mitcad_vec3::{add_scaled, dot, sub, unit};
        let (copy, cone, original) = copy;
        let kernel = self.kernel();
        let cut = self.cone_cut(of, body, copy, cone, original, before)?;
        if cut.wall.is_some() && unsplit(&cut.face) == unsplit(copy) {
            // Cut into the copy itself.
            return Span::of(&self.cut_there(of, body, &cut, before)?.thread);
        }
        let there = cut.stretch?;
        let by_cones = || {
            let thread = self.whole_coned_copy((of, sized), body, copy, cone?, original, before)?;
            Span::of(&thread)
        };
        let copies = copies_between(copy, original)?;
        if self.bodies_set_since(of.by, &copies, None)
            && let Some(span) = by_cones()
        {
            return Some(span);
        }
        // What the cone left of a face at the marker.
        let left = |on: BodyUid, face: &FaceName| {
            let shape = self.body_shape(on)?;
            let walls = self.body_history(&of.steps).cut_walls_on(on);
            let found = find_face(kernel, shape, walls, face)?;
            kernel.face_cylinder(shape, &found).ok()
        };
        let on_copy = left(body, copy)?;
        let own = self
            .bodies()
            .into_iter()
            .filter(|b| cut.body.is_none_or(|on| on == b.uid))
            .find_map(|b| {
                let on_cut = left(b.uid, &cut.face)?;
                Some((on_cut, self.cut_there(of, b.uid, &cut, before)?))
            });
        let Some((on_cut, own)) = own else {
            return by_cones();
        };
        let here = own.stretch;
        let across = there.across / here.across;
        let stretched = there.along / here.along;
        // The copy is that face moved, mirrored or scaled, with its
        // cylinder's axis: the same length and radius, or those scaled with
        // it. (A copy a later feature cut otherwise is not, nor one of a face
        // that a join closed some of.)
        const SAME: f64 = 1e-6;
        if (on_copy.length - on_cut.length * stretched).abs() > SAME
            || (on_copy.radius - on_cut.radius * across).abs() > SAME
        {
            return by_cones();
        }
        let (from, along) = (on_cut.axis.origin, unit(on_cut.axis.direction)?);
        let (to, onto) = (on_copy.axis.origin, unit(on_copy.axis.direction)?);
        Some(
            Span::of(&own.thread)?
                .carried(|p| add_scaled(to, onto, dot(sub(p, from), along) * stretched)),
        )
    }

    fn thread_json_from(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        face: &FaceName,
        copy: bool,
        start: Option<&Plane>,
    ) -> Option<Value> {
        // On a body that a join made of others, asked for without telling
        // where its face came from.
        let joined = of.came.is_none() && !copy;
        let joined = joined
            .then(|| self.came_with_join(of, body, face))
            .flatten();
        let joined = joined.map(|came| ThreadOf {
            came: Some(came),
            ..of.clone()
        });
        let of = joined.as_ref().unwrap_or(of);
        let shape = self.measured_on(of, body)?;
        let kernel = self.kernel();
        let entry = of.entry;
        let size = &of.size;
        // What later scales of its bodies made of the thread, and the size it
        // has with them (mitcad#7249). It is measured as it was cut, with the
        // size it was cut at and the lengths given for it, on its face made
        // as large as that was then.
        let history = self.body_history(&of.steps);
        let stretched = match of.stretched {
            Some(stretched) => stretched,
            None if of.as_made => BodyStretch::NONE,
            None => history.in_place(of.cut_by(), body, &[], face)?,
        };
        let data = of.data.clone()?;
        let there = of.at_size(stretched)?;
        let now = there.data.clone()?;
        // The face on the body at the marker. It shows where the thread
        // runs (less the cones of its end chamfers) when pieces of it stay
        // between the grooves: a cosmetic thread's face, or a modelled
        // thread's whose crest lies on it. A modelled thread whose crest
        // lies off its face (a class's diameters, a radial clearance) cuts
        // away, or covers, all of the face along the thread: what is left
        // of it lies outside the thread's part only (nothing for a thread
        // over the whole face), so it is measured as it was before the
        // thread instead (mitcad#628), as is a modelled thread's face whose
        // pieces at the marker are no one cylinder.
        //
        // (A cut's wall a later sheet feature named otherwise is found by
        // its other name, mitcad#7450; a tapped hole's own walls there are
        // listed by `rebuilt_walls_json`, from the side the hole starts on,
        // and on a body that its own was joined into by the name known there,
        // mitcad#7790.)
        let sheet_walls = match entry.def {
            FeatureDef::Hole(_) => CutWalls::NONE,
            _ => history.cut_walls_on(body),
        };
        let named = of.found.clone();
        let named = named.or_else(|| find_face(kernel, shape, sheet_walls, face));
        let at_marker = named.map(|found| {
            let cylinder = kernel.face_cylinder(shape, &found).ok().map(|now| {
                let now = match start {
                    Some(plane) => started_at(now, plane),
                    None => now,
                };
                Cylinder {
                    radius: now.radius / stretched.across,
                    length: now.length / stretched.along,
                    ..now
                }
            });
            (found, cylinder)
        });
        // An undercut's groove (mitcad#3137) cuts the face, modelled thread
        // or cosmetic: what is left of it at the marker ends at the groove
        // or lies in pieces on both sides of it, so the face is measured as
        // it was before the thread, and the groove is taken off the span.
        // So does a cosmetic tapering thread's cone (mitcad#5137), which
        // takes the face along the thread's part: what is left of it lies
        // past the cone. (A copy is measured on itself; `copies_json` gives
        // it the original's span, mitcad#5546.)
        let coned = of.tapers && !of.modeled && !copy;
        // For mating threads a modelled Thread feature's is measured as it
        // was too (mitcad#6703): a part is measured from the face's ends,
        // which its end chamfers took.
        let exact = of.reach && of.modeled;
        let spans = of.undercut.is_none()
            && !coned
            && !(exact && of.on_input)
            && at_marker.as_ref().is_some_and(|(_, cylinder)| {
                !of.modeled || cylinder.as_ref().is_some_and(|c| !crest_off(of, &data, c))
            });
        // The face the thread is on, its cylinder, and whether that face
        // lost the ends the chamfers took (measured on the body at the
        // marker) or not (as it was before the thread). Without the face as
        // it was (a result stored before mitcad#628 has no wall of a part),
        // the face at the marker is measured.
        //
        // On a body its own was joined into (mitcad#7420) a part of the face
        // is measured from the ends the face had before, of which the join
        // may have closed one, and a face in pieces that are no one cylinder
        // where it came from; a face that a feature moved or resized on its
        // body as it is there.
        let left = at_marker.as_ref().and_then(|(_, cylinder)| *cylinder);
        let left = left.map(|now| Cylinder {
            length: now.length * stretched.along,
            ..now
        });
        let before = match of.wall {
            Some(wall) => Some((face.clone(), Some(wall.cylinder), Some(wall.high))),
            None if spans => of
                .came
                .filter(|_| of.part.is_some() || left.is_none())
                .and_then(|came| {
                    let (found, was) = self.face_threaded(of, came.from, face)?;
                    let stands = left.is_none_or(|now| {
                        let there = was.zip(came.moved).and_then(|(was, by)| carried(&was, &by));
                        there.is_some_and(|there| places_on(&there, &now).is_some())
                    });
                    stands.then_some((found, was, None))
                }),
            None => self.face_before(of, body, face),
        };
        // Nothing is left of a thread whose cone is gone, though some of the
        // face past it may be (mitcad#7638).
        if coned
            && before.is_none()
            && let Some((found, _)) = &at_marker
            && self.cone_is_gone(of, of.came.map_or(body, |came| came.from), found, shape)
        {
            return None;
        }
        let given = face;
        let (face, measured, trimmed, hole_start_high) = match (before, at_marker) {
            (Some((found, cylinder, start_high)), _) => (found, cylinder, false, start_high),
            // (Not where that shows nothing of the thread, mitcad#6703.)
            (None, Some(_)) if exact && !spans => return None,
            (None, Some((found, cylinder))) => (found, cylinder, true, None),
            (None, None) => return None,
        };
        let face = &face;
        // Its axis where the body is now: that of the face as it was before
        // the thread moved with it (mitcad#7249). Listed without a place
        // where one of the features told no motion.
        let cylinder = measured.and_then(|measured| {
            if trimmed || of.as_made {
                return Some(measured);
            }
            let moved = match of.came {
                Some(came) => came.moved,
                None => history.motion(of.cut_by(), body, face),
            };
            carried(&measured, &moved?)
        });
        // A cosmetic tapering tapped hole's part, measured from the hole's
        // start as the hole measured it (mitcad#5137).
        let part = match (of.part, hole_start_high) {
            (Some((length, offset, _)), Some(high)) if coned => Some((length, offset, high)),
            (part, _) => part,
        };
        let mut thread = json!({
            "feature": entry.uid,
            "name": entry.name,
            "body": body,
            "face": of.found.as_ref().unwrap_or(face),
            "standard": size.standard,
            "designation": now.designation,
            "class": size.class,
            "right_handed": size.right_handed,
            "modeled": of.modeled,
            "major_diameter": now.major,
            "minor_diameter": now.minor,
            "pitch": now.pitch,
        });
        // A custom thread's basis (mitcad#4503); its designation and class
        // are the ones above; its basic pitch diameter.
        if size.standard == ThreadStandard::Custom {
            thread["basis"] = json!(now.family);
            thread["pitch_diameter"] = json!(now.pitch_diameter);
            // The size's own diameters stay apart from those the feature
            // gives its profile (mitcad#7288); a calculated profile without
            // a core has none.
            if !now.has_core() {
                thread["minor_diameter"] = Value::Null;
                thread["pitch_diameter"] = Value::Null;
            }
            if let (Some((major, minor)), Some(pitch)) = (there.profile.0, there.pitch_diameter) {
                thread["profile"] = json!({
                    "major_diameter": major,
                    "minor_diameter": minor,
                    "pitch_diameter": pitch,
                });
            }
        }
        // A taper pipe thread's taper on the diameter (mitcad#733).
        if let Some(taper) = now.taper.filter(|_| of.tapers) {
            thread["taper"] = json!(taper.per_length);
        }
        // A multi-start thread's starts and lead (mitcad#893).
        if of.starts > 1 {
            thread["starts"] = json!(of.starts);
            thread["lead"] = json!(now.pitch * f64::from(of.starts));
        }
        // A tapped hole's thread along part of its wall: its depth from the
        // hole's start, as the hole's callout gives it (mitcad#3310: the
        // drawing sheet's callouts read it here).
        if let (FeatureDef::Hole(_), Some((length, offset, _))) = (&entry.def, of.part) {
            thread["depth"] = json!((offset + length) * stretched.along);
        }
        if let Some(cylinder) = cylinder {
            // The cones of end chamfers take `low` and `high` off the face's
            // ends, and the thread starts where a cone meets the cylinder.
            // On the face at the marker that is a cosmetic thread's face
            // (what a modelled thread whose crest lies on its face leaves of
            // it ends at the cones already); the part is measured on the
            // face as it was. On the face as it was before a modelled
            // thread, the cones are measured to its crest (mitcad#433,
            // mitcad#628).
            let chamfer = of.chamfer.filter(|_| !trimmed || !of.modeled);
            let (low, high) = match chamfer {
                Some(chamfer) => {
                    let depth = chamfer_depth(of, &data, &cylinder, chamfer);
                    // On a copy, the chamfer's faces are the copy's own
                    // (mitcad#2537).
                    let made = |role: &str| {
                        if copy {
                            // (The copy's name too, where the sheet has
                            // another, mitcad#7797.)
                            [face, given].iter().any(|of_face| {
                                made_on_copy(of.by, role, of_face)
                                    .iter()
                                    .any(|name| has_face(kernel, shape, name))
                            })
                        } else {
                            // (Named after the wall as the thread was
                            // given it, mitcad#7450.)
                            [face, given].iter().any(|of_face| {
                                has_face(kernel, shape, &derived(of.by, role, of_face))
                            })
                        }
                    };
                    let cut = |role: &str| {
                        if made(role) { depth } else { 0.0 }
                    };
                    (cut("thread_chamfer_low"), cut("thread_chamfer_high"))
                }
                None => (0.0, 0.0),
            };
            // The face as it was, and where the face measured starts on it.
            let (whole, base) = if trimmed {
                (cylinder.length + low + high, low)
            } else {
                (cylinder.length, 0.0)
            };
            let (from, to) = match part {
                None => (0.0, whole),
                Some((length, offset, true)) => (whole - offset - length, whole - offset),
                Some((length, offset, false)) => (offset, offset + length),
            };
            // The thread stops at its undercut's groove (mitcad#3137), on
            // the face as it was (the face at the marker, a copy's or one
            // of a result stored before, has lost the groove's span
            // already).
            let undercut = of
                .undercut
                .filter(|_| !trimmed)
                .and_then(|u| Some((u.ends, u.width(&data, cylinder.internal)?)));
            let (from, to) = match undercut {
                Some((ends, width)) => undercut_span((from, to), whole, ends, width),
                None => (from, to),
            };
            // With the end chamfers of its own that the thread runs into
            // (mitcad#6575).
            let reach_from = if low > 0.0 && from < low { 0.0 } else { from };
            let reach_to = if high > 0.0 && to > whole - high {
                whole
            } else {
                to
            };
            let mut reach = (reach_from - base, reach_to - base);
            let (mut from, mut to) = (from.max(low) - base, to.min(whole - high) - base);
            // What a join or another feature closed or cut off of the face is
            // not threaded any more (mitcad#7420, mitcad#7427). (A tapering
            // thread's cone and a crest off the face take it along the
            // thread: what is left does not show it. The cone does, below.)
            let shows = of.came.is_some()
                && !trimmed
                && !(of.tapers && !of.modeled)
                && !(of.modeled && crest_off(of, &data, &cylinder));
            let closed = left
                .filter(|_| shows)
                .and_then(|now| places_on(&cylinder, &now));
            if let Some((first, last)) = closed {
                let (first, last) = (first / stretched.along, last / stretched.along);
                if first > from + NEAR {
                    (from, reach.0) = (first, first);
                }
                if last < to - NEAR {
                    (to, reach.1) = (last, last);
                }
                if to - from <= NEAR {
                    return None;
                }
            }
            // (On the body as it is now.)
            let at = |t: f64| -> [f64; 3] {
                let t = t * stretched.along;
                std::array::from_fn(|i| cylinder.axis.origin[i] + t * cylinder.axis.direction[i])
            };
            thread["internal"] = json!(cylinder.internal);
            thread["radius"] = json!(cylinder.radius * stretched.across);
            if exact {
                let (crest, root) = profile_diameters(of, &data, cylinder.internal);
                thread["crest_diameter"] = json!(crest);
                thread["root_diameter"] = json!(root);
                thread["adds_material"] = json!(adds_material(of, &data, cylinder.internal));
                // The bore or the shaft it was cut into (mitcad#7221): a
                // tapped hole's as the hole measured it, whose crests may
                // end short of its ends.
                let kept = (!of.on_input).then(|| self.threaded_wall(entry.uid, body, face));
                thread["wall"] = json!(match kept.flatten() {
                    Some(kept) => [kept.cylinder.axis.origin, axis_end(&kept.cylinder)],
                    None => [at(-base), at(whole - base)],
                });
            }
            // A tapering thread's diameters where it starts and its gauge
            // plane (mitcad#4653): a drawing's lines start from those, and
            // a dimension of them measures the major diameter there.
            if let Some(taper) = now.taper.filter(|_| of.tapers) {
                let (start_major, start_minor) = there
                    .profile
                    .0
                    .or_else(|| {
                        now.taper_start(cylinder.internal)
                            .map(|(major, minor, _)| (major, minor))
                    })
                    .unwrap_or((now.major, now.minor));
                let (gauge_length, gauge_major) =
                    gauge_plane(&taper, cylinder.internal, start_major);
                thread["start_major_diameter"] = json!(start_major);
                thread["start_minor_diameter"] = json!(start_minor);
                thread["gauge_length"] = json!(gauge_length);
                thread["gauge_major_diameter"] = json!(gauge_major);
                // Where it starts (mitcad#5137), as the kernel takes it: at
                // the end its part is measured from; over the whole face at
                // its one free end, else at a tapped hole's start or a
                // thread feature's `location`. The start diameters are
                // there, at `end` when true, else at `start`.
                let from_high = match part {
                    Some((_, _, high)) => high,
                    None => hole_start_high
                        .or_else(|| {
                            if !of.on_input || trimmed {
                                return None;
                            }
                            // (On the body as it was then.)
                            let on = of.came.map_or(body, |came| came.from);
                            let before = self.body_before(of.by, on)?;
                            free_end_high(kernel, before, &measured?, data.pitch)
                        })
                        .unwrap_or(of.starts_high),
                };
                thread["taper_from_end"] = json!(from_high);
            }
            thread["start"] = json!(at(from));
            thread["end"] = json!(at(to));
            if of.reach {
                thread["reach_start"] = json!(at(reach.0));
                thread["reach_end"] = json!(at(reach.1));
            }
            // What later features left of a cosmetic tapering thread shows on
            // its cone (mitcad#7638).
            let on = of.came.map_or(body, |came| came.from);
            let changed = coned
                && !of.as_cut
                && (on != body || self.bodies_set_since(of.by, &[], Some(body)));
            let moved = changed.then(|| match of.came {
                Some(came) => came.moved,
                None => history.motion(of.by, body, face),
            });
            if let Some(moved) = moved.flatten() {
                let cone = derived(of.by, TAPER, face);
                let cut = ConeCutOn {
                    by: of.by,
                    body: on,
                    cone: &cone,
                    wall: face,
                    moved,
                };
                let now = ConeNow {
                    body,
                    cone: &cone,
                    wall: face,
                };
                if self.end_at_cone(&mut thread, &cut, &now) == Some(false) {
                    return None;
                }
            }
        }
        if of.reach {
            // A cosmetic tapering thread's cone, which a design that has the
            // body from here finds the thread by (mitcad#6756): it takes the
            // face's place.
            if of.tapers && !of.modeled {
                let cones = if copy {
                    made_on_copy(of.by, TAPER, face)
                } else {
                    vec![derived(of.by, TAPER, face)]
                };
                if let Some(cone) = cones.iter().find(|cone| has_face(kernel, shape, cone)) {
                    thread["cone"] = json!(cone);
                }
            }
            thread["basis"] = json!(now.family);
            thread["starts"] = json!(of.starts);
            thread["tapers"] = json!(of.tapers || now.taper.is_some());
            // What a scaled copy where this design is linked takes its size
            // from (mitcad#7033).
            let given = there.given;
            thread["given"] = json!(given.unwrap_or_else(|| GivenSize::of(size.standard, &now)));
        }
        Some(thread)
    }

    fn face_threaded(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        face: &FaceName,
    ) -> Option<(FaceName, Option<Cylinder>)> {
        // A face a pattern or mirror put it on by its place is kept as it was
        // (mitcad#6742).
        let kept = of
            .placed
            .iter()
            .find(|p| p.thread == of.entry.uid && p.body == body && p.face == *face);
        if let Some(placed) = kept {
            return Some((placed.face.clone(), Some(placed.cylinder)));
        }
        let kernel = self.kernel();
        // (A tapped hole makes its wall itself: no body before it has it.)
        let was = if of.on_input {
            self.body_before(of.by, body)?
        } else if let Some(wall) = self.threaded_wall(of.entry.uid, body, face) {
            return Some((face.clone(), Some(wall.cylinder)));
        } else {
            self.body_after(of.by, body)?
        };
        let walls = self.body_history(&of.steps).cut_walls_on(body);
        let found = find_face(kernel, was, walls, face)?;
        let cylinder = kernel.face_cylinder(was, &found).ok();
        Some((found, cylinder))
    }

    fn face_before(&self, of: &ThreadOf<'_>, body: BodyUid, face: &FaceName) -> Option<FaceBefore> {
        let shape = self.measured_on(of, body)?;
        let kernel = self.kernel();
        let entry = of.entry;
        // (On a body it was joined into too, mitcad#7420.)
        let on = of.came.map_or(body, |came| came.from);
        if of.on_input {
            // A thread feature's face is on the body before the feature
            // (mitcad#433); the faces the feature made from it stand in its
            // place.
            let (found, cylinder) = self.face_threaded(of, on, face)?;
            // (A cosmetic thread's undercut makes the groove's faces,
            // mitcad#3137, a cosmetic tapering thread its cone's,
            // mitcad#5137.)
            let made = [
                "thread",
                "thread_chamfer_low",
                "thread_chamfer_high",
                "thread_undercut",
                "thread_taper",
            ]
            .into_iter()
            .any(|role| has_face(kernel, shape, &derived(of.by, role, &found)));
            if !made {
                return None;
            }
            Some((found, cylinder, None))
        } else {
            // A tapped hole makes its wall in the same step as the thread,
            // so no body before the hole has it: the hole measured it
            // before cutting the thread (mitcad#436, mitcad#628), a wall
            // with a recess too (mitcad#3137), or with a cosmetic tapering
            // thread's cone (mitcad#5137). Its thread faces stand in its
            // place, or the recess's or the cone's of a cosmetic thread.
            // On another body that was joined to this one since, too
            // (mitcad#7252).
            let wall = self
                .threaded_wall(entry.uid, on, face)
                .or_else(|| self.joined_wall(of, body, face))?;
            let made = ["thread", "thread_undercut", "thread_taper"]
                .into_iter()
                .any(|role| has_face(kernel, shape, &derived(of.by, role, face)));
            if !made {
                return None;
            }
            Some((face.clone(), Some(wall.cylinder), Some(wall.start_high)))
        }
    }

    fn joined_wall(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        face: &FaceName,
    ) -> Option<&ThreadedWall> {
        let by = of.entry.uid;
        let output = self.feature_result(by)?.output.as_deref()?;
        let history = self.body_history(&of.steps);
        let read = WallsBefore::default();
        output
            .threaded_walls
            .iter()
            .filter(|kept| kept.wall == *face)
            .find(|kept| {
                history
                    .wall_joined_to(by, kept.body, face, &read)
                    .contains(&body)
            })
    }

    fn rebuilt_walls_json(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        walls: &[FaceName],
        placement: &HolePlacement,
    ) -> Vec<Value> {
        if !of.is_plain_cosmetic() {
            return Vec::new();
        }
        let Some(shape) = self.body_shape(body) else {
            return Vec::new();
        };
        let kernel = self.kernel();
        if walls
            .iter()
            .any(|wall| find_face(kernel, shape, CutWalls::NONE, wall).is_some())
        {
            return Vec::new();
        }
        // Only a body the hole cut, its walls there as it left the body
        // (the faces of others are not listed).
        let cut = self
            .body_after(of.entry.uid, body)
            .is_some_and(|made| walls.iter().any(|wall| has_face(kernel, made, wall)));
        if !cut {
            return Vec::new();
        }
        let mut threads = Vec::new();
        for wall in sheet_walls_of(kernel, shape, of.entry.uid) {
            let internal = kernel
                .face_cylinder(shape, &wall)
                .is_ok_and(|cylinder| cylinder.internal);
            if !internal {
                continue;
            }
            let start = self.hole_start_side(of, body, (body, shape), walls, placement, &wall);
            threads.extend(self.thread_json_from(of, body, &wall, false, start.as_ref()));
        }
        threads
    }

    fn taken_start(
        &self,
        of: &ThreadOf<'_>,
        there: &TakenFace,
        (walls, placement): (&[FaceName], &HolePlacement),
        before: &WallsBefore,
    ) -> Option<Plane> {
        let now = there.wall.as_ref()?;
        let kernel = self.kernel();
        let now = kernel.face_cylinder(self.body_shape(there.on)?, now).ok()?;
        // Its start as the join found it, folded or not since it was drilled.
        let history = self.body_history(&of.steps);
        let from = there.came.from;
        let (last, was) = history.taken_from(there.by, from, there.on)?;
        let wall = find_face(kernel, was, history.cut_walls_on(from), &there.face)?;
        let mut cylinder = kernel.face_cylinder(was, &wall).ok()?;
        if wall != there.face
            && let Some(side) = self.hole_start_side(of, from, (from, was), walls, placement, &wall)
        {
            cylinder = started_at(cylinder, &side);
        }
        let ways = history.ways(last, there.on, &[], &there.face, before);
        let ways = ways.iter().filter(|way| way.body == from);
        ways.filter_map(|way| carried(&cylinder, &way.moved?))
            .find(|there| off_axis(there.axis.origin, &now.axis) <= COAXIAL)
            .map(|there| Plane {
                origin: there.axis.origin,
                normal: there.axis.direction,
            })
    }

    fn copied_start(
        &self,
        of: &ThreadOf<'_>,
        (body, found): (BodyUid, &FaceName),
        (original, copies): (&FaceName, &CopyTrail),
        before: &WallsBefore,
    ) -> Option<Plane> {
        let FeatureDef::Hole(def) = &of.entry.def else {
            return None;
        };
        let shape = self.body_shape(body)?;
        let now = self.kernel().face_cylinder(shape, found).ok()?;
        let history = self.body_history(&of.steps);
        let ways = history.ways(of.by, body, copies, original, before);
        let as_drilled = ways.iter().find_map(|way| {
            let (start, into) = self.drilled_start(of, way.body, original)?;
            let moved = way.moved?;
            let start = moved.apply_point(start);
            (off_axis(start, &now.axis) <= COAXIAL).then(|| Plane {
                origin: start,
                normal: moved.apply_vector(into),
            })
        });
        as_drilled.or_else(|| {
            let mut bodies = ways.iter().map(|way| way.body);
            bodies.find_map(|drilled| {
                let walls = std::slice::from_ref(original);
                self.hole_start_side(of, drilled, (body, shape), walls, &def.placement, found)
            })
        })
    }

    fn hole_start_side(
        &self,
        of: &ThreadOf<'_>,
        drilled: BodyUid,
        (body, shape): (BodyUid, &K::Shape),
        walls: &[FaceName],
        placement: &HolePlacement,
        rebuilt: &FaceName,
    ) -> Option<Plane> {
        let kernel = self.kernel();
        // (A copy has them by the copy's names until it is built again,
        // mitcad#7797.)
        let history = self.body_history(&of.steps);
        let here = history.cut_walls_on(body);
        // The face the hole was placed on, where the sheet keeps it (a
        // panel's front or back keeps its name through Unfold and Refold).
        let placed = match placement {
            HolePlacement::Face { face, .. } | HolePlacement::FaceOffsets { face, .. } => {
                Some(face)
            }
            // The face a sketch's holes start on (mitcad#6134).
            HolePlacement::SketchPoints {
                start: Some(GeomRef::Face { face, .. }),
                ..
            } => Some(face),
            _ => None,
        };
        if let Some(plane) = placed
            .and_then(|face| find_face(kernel, shape, here, face))
            .and_then(|face| kernel.face_plane(shape, &face).ok())
        {
            return Some(plane);
        }
        // Else the front or back of the wall's panel: the one the hole's
        // start lay on as the hole left the body, its wall's axis pointing
        // into the material from there (as the query measures the hole on
        // the body it made), or out where the hole measured so.
        let Some(PickedFace::Wall(SheetDomainRef::Panel(panel), _)) =
            parse_face(&rebuilt.to_string())
        else {
            return None;
        };
        let caps: Vec<FaceName> = ["sheet_front", "sheet_back"]
            .into_iter()
            .filter_map(|role| {
                format!("{}:{role}({})", panel.feature, panel.slot)
                    .parse::<FaceName>()
                    .ok()
            })
            .collect();
        let made = self.body_after(of.entry.uid, drilled)?;
        let starts: Vec<[f64; 3]> = walls
            .iter()
            .filter_map(|wall| Some(self.drilled_start(of, drilled, wall)?.0))
            .collect();
        let cap = caps.iter().find(|cap| {
            find_face(kernel, made, history.cut_walls_on(drilled), cap)
                .and_then(|cap| kernel.face_plane(made, &cap).ok())
                .is_some_and(|plane| {
                    starts
                        .iter()
                        .any(|start| off_plane(*start, &plane) <= ON_START_SIDE)
                })
        })?;
        let cap = find_face(kernel, shape, here, cap)?;
        kernel.face_plane(shape, &cap).ok()
    }

    fn drilled_start(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        wall: &FaceName,
    ) -> Option<([f64; 3], [f64; 3])> {
        let kernel = self.kernel();
        let hole = of.entry.uid;
        let made = self.body_after(hole, body)?;
        let found = find_face(kernel, made, CutWalls::NONE, wall)?;
        let cylinder = kernel.face_cylinder(made, &found).ok()?;
        let along = cylinder.axis.direction;
        let high = self
            .threaded_wall(hole, body, wall)
            .is_some_and(|w| w.start_high);
        Some(if high {
            (axis_end(&cylinder), along.map(|d| -d))
        } else {
            (cylinder.axis.origin, along)
        })
    }
}

/// How far a tapped hole's start may lie off the plane of the sheet's
/// front or back it started on (mm, mitcad#5764).
const ON_START_SIDE: f64 = 1.0e-4;

/// The high end of a cylindrical face's axis.
fn axis_end(cylinder: &Cylinder) -> [f64; 3] {
    let axis = &cylinder.axis;
    std::array::from_fn(|i| axis.origin[i] + cylinder.length * axis.direction[i])
}

/// The distance of a point from an axis.
fn off_axis(point: [f64; 3], axis: &Axis) -> f64 {
    use mitcad_vec3::{add_scaled, distance, dot, sub};
    let along = dot(sub(point, axis.origin), axis.direction);
    distance(point, add_scaled(axis.origin, axis.direction, along))
}

/// The distance of a point from a plane.
fn off_plane(point: [f64; 3], plane: &Plane) -> f64 {
    (0..3)
        .map(|i| (point[i] - plane.origin[i]) * plane.normal[i])
        .sum::<f64>()
        .abs()
}

/// `cylinder` with its axis starting at the end nearer `start` (mitcad#5764):
/// the same face, its axis turned round when its high end is the nearer.
fn started_at(cylinder: Cylinder, start: &Plane) -> Cylinder {
    let high = axis_end(&cylinder);
    if off_plane(high, start) < off_plane(cylinder.axis.origin, start) {
        Cylinder {
            axis: Axis {
                origin: high,
                direction: cylinder.axis.direction.map(|d| -d),
            },
            ..cylinder
        }
    } else {
        cylinder
    }
}

/// The walls of a sheet body along the sheet's curves feature `feature`
/// made (a hole's, mitcad#5764): `<panel>:sheet_side<slot>(<feature>:
/// sheet_curve(<k>))`, by their names without piece numbers, in the order
/// of their names.
fn sheet_walls_of<K: Kernel>(kernel: &K, shape: &K::Shape, feature: FeatureUid) -> Vec<FaceName> {
    let Ok(faces) = kernel.faces(shape) else {
        return Vec::new();
    };
    let mut walls: Vec<FaceName> = Vec::new();
    for name in faces.iter().flat_map(|info| info.names.iter()) {
        let ours = matches!(
            parse_face(name),
            Some(PickedFace::Wall(
                SheetDomainRef::Panel(_),
                SheetCurveId::Generated { feature: by, .. }
            )) if by == feature
        );
        if !ours {
            continue;
        }
        let Ok(mut face) = name.parse::<FaceName>() else {
            continue;
        };
        face.split.clear();
        if !walls.contains(&face) {
            walls.push(face);
        }
    }
    walls.sort_by_cached_key(ToString::to_string);
    walls
}

/// A modelled thread's crest and root diameters on a face (internal or
/// external): the size's major and minor diameters (a trapezoidal thread's
/// with its crest clearance, `ThreadData::profile`) or the class's given
/// ones, moved by the radial clearance.
fn profile_diameters(of: &ThreadOf<'_>, data: &ThreadData, internal: bool) -> (f64, f64) {
    let (diameters, radial) = of.profile;
    let (major, minor) = diameters.unwrap_or_else(|| {
        let (major, minor, _) = data.profile(internal);
        (major, minor)
    });
    if internal {
        (minor + 2.0 * radial, major + 2.0 * radial)
    } else {
        (major - 2.0 * radial, minor - 2.0 * radial)
    }
}

/// How far an end chamfer of the thread `of`, by its angle and its diameter
/// when given, reaches along the face `cylinder` from its end.
fn chamfer_depth(
    of: &ThreadOf<'_>,
    data: &ThreadData,
    cylinder: &Cylinder,
    (angle, diameter): (f64, Option<f64>),
) -> f64 {
    let diameter = |root: Option<f64>| {
        diameter.unwrap_or_else(|| default_chamfer_diameter(data, cylinder.internal, root))
    };
    if of.modeled {
        // From the chamfer's diameter at the end to the crest, which the cut
        // profile leaves.
        let (crest, root) = profile_diameters(of, data, cylinder.internal);
        (crest - diameter(Some(root))).abs() / 2.0 / angle.tan()
    } else {
        (cylinder.radius - diameter(None) / 2.0).abs() / angle.tan()
    }
}

/// Whether the diameters given a modelled thread leave more material than
/// its size's basic profile (mitcad#6703): one of them larger on an external
/// thread, smaller on an internal one.
fn adds_material(of: &ThreadOf<'_>, data: &ThreadData, internal: bool) -> bool {
    let (Some((major, minor)), Some(pitch)) = (of.profile.0, of.pitch_diameter) else {
        return false;
    };
    let basic = data.profile(internal);
    [(major, basic.0), (minor, basic.1), (pitch, basic.2)]
        .into_iter()
        .any(|(own, basic)| {
            let more = if internal { basic - own } else { own - basic };
            more > crate::thread_mates::SAME_SIZE
        })
}

/// A tapering thread's gauge plane (mitcad#4653): how far from where it
/// starts it lies and the thread's major diameter there, for a thread whose
/// major diameter is `start_major` where it starts. It is where the pitch
/// diameter is the internal thread's at its opening: ISO 7-1's gauge plane
/// (its major diameter there the size's gauge diameter), NPT's hand-tight
/// plane (E1). So at an internal thread's opening, where it starts, and
/// along an external one, which grows from its small end, ISO 7-1's gauge
/// length or NPT's L1 from there.
fn gauge_plane(taper: &thread_table::Taper, internal: bool, start_major: f64) -> (f64, f64) {
    if internal || taper.per_length <= 0.0 {
        return (0.0, start_major);
    }
    let length = ((taper.internal_start - taper.external_start) / taper.per_length).max(0.0);
    (length, start_major + taper.per_length * length)
}

/// Whether a modelled thread's crest lies off the face's cylinder (by more
/// than the kernel's 1e-6 mm), so that the thread takes or covers all of
/// the face along its part (mitcad#628).
fn crest_off(of: &ThreadOf<'_>, data: &ThreadData, cylinder: &Cylinder) -> bool {
    let (crest, _) = profile_diameters(of, data, cylinder.internal);
    (crest / 2.0 - cylinder.radius).abs() > CREST_ON_FACE
}

/// Over a whole face, the one end of it that is free (nothing of the body
/// before the thread past it), as the kernel looks for it where a tapering
/// thread starts (mitcad#733, mitcad#5137): material at radii a tenth of a
/// pitch around the face's, a twentieth or a quarter of a pitch past the
/// end, at eight angles. Whether it is the high end of the cylinder's
/// axis; None when both or neither end is free, or the kernel cannot tell.
fn free_end_high<K: Kernel>(
    kernel: &K,
    before: &K::Shape,
    cylinder: &Cylinder,
    pitch: f64,
) -> Option<bool> {
    use mitcad_vec3::{add_scaled, cross, unit};
    let along = unit(cylinder.axis.direction)?;
    // Two directions across the axis.
    let least = (0..3)
        .min_by(|&a, &b| along[a].abs().total_cmp(&along[b].abs()))
        .unwrap_or(0);
    let mut other = [0.0; 3];
    other[least] = 1.0;
    let across = unit(cross(along, other))?;
    let third = cross(along, across);
    let radius = cylinder.radius;
    let margin = 0.1 * pitch;
    let inner = (radius - margin).max(0.5 * radius);
    let outer = radius + margin;
    let mut points = Vec::new();
    for (at, side) in [(0.0, -1.0), (cylinder.length, 1.0)] {
        for past in [0.05, 0.25] {
            let centre = add_scaled(cylinder.axis.origin, along, at + side * past * pitch);
            for k in 0..8 {
                let angle = std::f64::consts::TAU * f64::from(k) / 8.0;
                let (sin, cos) = angle.sin_cos();
                for f in [0.05, 0.5, 0.95] {
                    let r = inner + f * (outer - inner);
                    let point = add_scaled(centre, across, r * cos);
                    points.push(add_scaled(point, third, r * sin));
                }
            }
        }
    }
    let inside = kernel.points_inside(before, &points).ok()?;
    if inside.len() != points.len() {
        return None;
    }
    let (low, high) = inside.split_at(points.len() / 2);
    let (free_low, free_high) = (!low.iter().any(|&i| i), !high.iter().any(|&i| i));
    (free_low != free_high).then_some(free_high)
}

/// A face of a shape by its name, or the face a sketch change renamed, as
/// the thread feature finds it (mitcad#272), or the wall of a cut in a sheet
/// under its other name, as `walls` tell it (mitcad#7450).
pub(super) fn find_face<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    walls: CutWalls<'_>,
    face: &FaceName,
) -> Option<FaceName> {
    if kernel.count_faces(shape, face).ok()? > 0 {
        return Some(face.clone());
    }
    crate::features::renamed::find_face_in(kernel, shape, walls, face).ok()?
}

fn has_face<K: Kernel>(kernel: &K, shape: &K::Shape, face: &FaceName) -> bool {
    kernel.count_faces(shape, face).is_ok_and(|n| n > 0)
}

/// Whether a shape has the face `face` that the feature `by` threaded, or what
/// the thread made of it.
fn is_left<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    walls: CutWalls<'_>,
    by: FeatureUid,
    face: &FaceName,
) -> bool {
    find_face(kernel, shape, walls, face).is_some()
        || ["thread", TAPER, "thread_undercut"]
            .into_iter()
            .any(|role| has_face(kernel, shape, &derived(by, role, face)))
}

/// `cylinder` with its axis where `moved` takes it, as large as it was.
fn carried(cylinder: &Cylinder, moved: &Transform) -> Option<Cylinder> {
    Some(Cylinder {
        axis: Axis {
            origin: moved.apply_point(cylinder.axis.origin),
            direction: mitcad_vec3::unit(moved.apply_vector(cylinder.axis.direction))?,
        },
        ..*cylinder
    })
}

/// Where the ends of the face `now` lie along the axis of `cylinder`, the
/// lower first; None where the two are no one cylinder (mitcad#7420).
fn places_on(cylinder: &Cylinder, now: &Cylinder) -> Option<(f64, f64)> {
    use mitcad_vec3::{add_scaled, distance, dot, sub};
    let axis = &cylinder.axis;
    let place = |end: [f64; 3]| {
        let along = dot(sub(end, axis.origin), axis.direction);
        let foot = add_scaled(axis.origin, axis.direction, along);
        (distance(end, foot) <= COAXIAL).then_some(along)
    };
    if (cylinder.radius - now.radius).abs() > thread_mates::SAME_SIZE {
        return None;
    }
    let (one, other) = (place(now.axis.origin)?, place(axis_end(now))?);
    Some((one.min(other), one.max(other)))
}

/// Whether the listed thread `own` runs along the middle of `thread`, another
/// of its feature's, on one face of one body.
fn covers(own: &Value, thread: &Value) -> bool {
    use mitcad_vec3::distance;
    let ends = |thread: &Value| {
        let read = |key: &str| serde_json::from_value::<[f64; 3]>(thread[key].clone()).ok();
        read("start").zip(read("end"))
    };
    if own["body"] != thread["body"] || own["face"] != thread["face"] {
        return false;
    }
    match (ends(own), ends(thread)) {
        (Some((start, end)), Some((from, to))) => {
            let middle: [f64; 3] = std::array::from_fn(|i| (from[i] + to[i]) / 2.0);
            let round = distance(start, middle) + distance(middle, end);
            round - distance(start, end) <= 1e-6
        }
        // (One without a place says no more than the one that is there.)
        (_, None) => true,
        (None, Some(_)) => false,
    }
}

/// `face` without the piece numbers of splits, its own and those of the
/// faces its name wraps (the copy of a piece, `F7:inst1(F4:thread_taper(
/// F3:hole0.wall)#1)`, is `F7:inst1(F4:thread_taper(F3:hole0.wall))`).
pub(super) fn unsplit(face: &FaceName) -> FaceName {
    let mut whole = face.clone();
    whole.split.clear();
    if let Some(RoleKey::Face(inner)) = &face.key {
        whole.key = Some(RoleKey::Face(Box::new(unsplit(inner))));
    }
    whole
}

/// The cone of a cosmetic tapering thread's cone `face` on `shape`
/// (mitcad#5554). Every face of the OCCT facade's taper tool takes the
/// cone's name, so where the tool's flat end lies in the material (where
/// a cone over the whole face meets a hole's closed end, past the face's
/// end) the name has a flat ring among its pieces too, and the pieces as a
/// whole lie on no one cone: then the cone is the piece's that lies on
/// one, each piece asked by its own name (`#1`, a copy's
/// `F7:inst1(F4:thread_taper(F3:hole0.wall)#1)`). None when no piece of
/// the name lies on a cone.
pub(super) fn taper_cone<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    face: &FaceName,
) -> Option<ConeFace> {
    if let Some(found) = find_face(kernel, shape, CutWalls::NONE, face)
        && let Ok(cone) = kernel.face_cone(shape, &found)
    {
        return Some(cone);
    }
    let whole = unsplit(face);
    let faces = kernel.faces(shape).ok()?;
    faces
        .iter()
        .flat_map(|info| info.names.iter())
        .filter_map(|name| name.parse::<FaceName>().ok())
        .filter(|piece| unsplit(piece) == whole)
        .find_map(|piece| kernel.face_cone(shape, &piece).ok())
}

/// The faces of a shape that are copies, a mirror's or a pattern's
/// (`<feature>:inst<k>(<face>)`, copies of copies inside), by their names
/// without the piece numbers of later splits (mitcad#2501), in the order of
/// their names (the threads query lists them so whatever order the kernel
/// keeps them in); and the faces of cosmetic tapering threads' cones on
/// copies of the threads' faces, by their names without any piece numbers
/// ([`unsplit`]), with those copies ([`coned_copy`],
/// mitcad#5554), in the order of the copies' names. None when the kernel
/// lists no faces. `own`: the cuts' own names of the walls in sheets on that
/// body, by which a wall that a sheet names is a copy too ([`CopiedFace`]).
fn copied_faces<K: Kernel>(kernel: &K, shape: &K::Shape, own: &OwnNames) -> OnBody {
    let Ok(faces) = kernel.faces(shape) else {
        return OnBody::default();
    };
    let mut on = OnBody::default();
    for name in faces.iter().flat_map(|info| info.names.iter()) {
        let Ok(mut face) = name.parse::<FaceName>() else {
            continue;
        };
        face.split.clear();
        // (A cone's pieces, and a copy of a piece, by the one name:
        // `taper_cone` finds the piece on the cone.)
        let cone = unsplit(&face);
        if let Some(threaded) =
            copy_under(&cone, &GROOVES).or_else(|| made_from(&cone, &GROOVES).cloned())
            && !on.grooves.iter().any(|(listed, _)| *listed == cone)
        {
            on.grooves.push((cone.clone(), threaded));
        }
        if let Some(copy) = coned_copy(&cone)
            && !on.cones.iter().any(|(listed, _)| *listed == cone)
        {
            on.cones.push((cone, copy));
        }
        let named = if own.is_empty() {
            face.clone()
        } else {
            own.own(&face)
        };
        if copied(&named).is_some() {
            let copy = CopiedFace {
                found: (named != face).then_some(face),
                face: named,
                either: !own.is_of_copy(),
            };
            if !on.copies.contains(&copy) {
                on.copies.push(copy);
            }
        }
    }
    on.copies.sort_by_cached_key(|copy| {
        (
            copy.face.to_string(),
            copy.found.as_ref().map(ToString::to_string),
        )
    });
    on.cones
        .sort_by_cached_key(|(cone, copy)| (copy.to_string(), cone.to_string()));
    on.grooves
        .sort_by_cached_key(|(groove, copy)| (copy.to_string(), groove.to_string()));
    on
}

/// The role of a cosmetic tapering thread's cone (mitcad#733), named after
/// the face it threads: `<thread>:thread_taper(<face>)`.
pub(super) const TAPER: &str = "thread_taper";

/// The roles of the faces of a modelled thread's grooves, named after the
/// face it threads: numbered along the thread, and from either end of it.
const GROOVES: [&str; 3] = ["thread", "low_thread", "high_thread"];

/// The names the faces of the grooves of thread feature or tapped hole
/// `thread` have on `face`, the face it threads or a copy of it
/// (mitcad#6703), without the pieces' numbers.
pub(super) fn groove_names(thread: FeatureUid, face: &FaceName) -> Vec<FaceName> {
    GROOVES
        .into_iter()
        .flat_map(|role| made_on_copy(thread, role, face))
        .collect()
}

/// The face a face of one of the `roles` a thread made was made from.
pub(super) fn made_from<'a>(made: &'a FaceName, roles: &[&str]) -> Option<&'a FaceName> {
    match &made.key {
        Some(RoleKey::Face(face)) if roles.contains(&made.role.as_str()) => Some(face),
        _ => None,
    }
}

/// The copy of a face that `cone`, a face of a cosmetic tapering thread's
/// cone on a mirror's or a pattern's copy, stands for (mitcad#5554): the
/// copy of the cone (`F7:inst1(F4:thread_taper(F3:hole0.wall))`) or the
/// cone of the thread repeated on the copy (`F7:thread_taper(F7:inst1(F3:
/// hole0.wall))`), through copies of copies, stands for `F7:inst1(F3:
/// hole0.wall)`. As [`made_on_copy`] names them: its names of the copy's
/// cone have this one among them. None for a face that is no cone on a
/// copy (the original's cone, a thread feature's own on a copied face).
fn coned_copy(cone: &FaceName) -> Option<FaceName> {
    copy_under(cone, &[TAPER])
}

/// [`coned_copy`] of any face a thread made, by its `roles`: a modelled
/// thread's grooves too (mitcad#6703).
pub(super) fn copy_under(made: &FaceName, roles: &[&str]) -> Option<FaceName> {
    if let Some(inner) = copied(made) {
        let under = copy_under(inner, roles).or_else(|| made_from(inner, roles).cloned())?;
        let mut copy = made.clone();
        copy.key = Some(RoleKey::Face(Box::new(under)));
        return Some(copy);
    }
    let face = made_from(made, roles)?;
    (copied(face).is_some() && face.feature == made.feature).then(|| face.clone())
}

/// How far from 1 a copy's factor is taken as no scale (mitcad#5684): a
/// rigid motion's rounding.
pub(super) const UNSCALED: f64 = 1e-9;

/// How far apart (mm) the length and the radius of a copy may lie from the
/// original's for the same size (mitcad#6736).
const SAME_SIZE: f64 = 1e-6;

/// How the patterns and mirrors that `copies` name, outermost first, built
/// the copy of the thread `of`'s face `original` ([`Document::copied_hole`],
/// [`Document::copied_thread`]).
fn copy_built<K: Kernel>(
    doc: &Document<K>,
    of: &ThreadOf<'_>,
    copies: &[(FeatureUid, String)],
    original: &FaceName,
) -> CopiedHole {
    if of.on_input {
        doc.copied_thread(original, copies)
    } else {
        doc.copied_hole(of.entry.uid, copies)
    }
}

/// Whether the copies `copier` makes carry thread feature `thread`
/// ([`copied_faces::carries`]).
pub(super) fn carries<K: Kernel>(
    doc: &Document<K>,
    copier: FeatureUid,
    thread: FeatureUid,
) -> bool {
    copied_faces::carries(
        &|uid| doc.feature(uid).map(|entry| &entry.def),
        &|uid| doc.features().position(|entry| entry.uid == uid),
        copier,
        thread,
    )
}

/// The thread of the copy that `copies` name, outermost first, of face
/// `original` of the thread `of`, as the copy was built:
///
/// - a tapped hole's with the values the patterns stepped for it or its row
///   of a table pattern set (its length, its offset, a custom thread's
///   size, mitcad#6736), as the copy's callout writes them;
/// - of a copy scaled (a Size per Step's, a pattern's `scale`,
///   mitcad#5684) at the size the copy takes, its factor that of each copy
///   around the original multiplied ([`Document::copy_scale`], 1 for a
///   copier that keeps no such element); where it was scaled whole its
///   length and offset scaled too (mitcad#6730);
/// - of a copy moved, turned or mirrored the original's.
///
/// None where no size is as small as the copy ([`ThreadOf::scaled`]).
fn copy_as_built<'a, K: Kernel>(
    doc: &Document<K>,
    of: &ThreadOf<'a>,
    copies: &[(FeatureUid, String)],
    original: &FaceName,
) -> Option<ThreadOf<'a>> {
    let factor: f64 = copies
        .iter()
        .map(|(copier, role)| doc.copy_scale(*copier, role).unwrap_or(1.0))
        .product();
    let scaled = (factor - 1.0).abs() > UNSCALED;
    if !scaled && !takes_values(of.entry) {
        return Some(of.clone());
    }
    let built = copy_built(doc, of, copies, original);
    let own = built
        .values()
        .and_then(|values| hole_thread(of.entry, values, of.reach, &of.steps))
        .unwrap_or_else(|| of.clone());
    if !scaled {
        return Some(own);
    }
    let cone = derived(of.by, TAPER, original);
    let history = doc.body_history(&of.steps);
    let stretch = built.stretch(|| {
        history
            .made_axis(of.by, original)
            .or_else(|| axis_of(doc, original, &cone))
    });
    own.scaled(factor, stretch.map_or(1.0, |(_, along)| along))
}

/// [`copy_as_built`] of the copy on `body`, with what the scales of the
/// bodies it was on made of it since (mitcad#7249, [`ThreadOf::stretched`]);
/// of the thread itself without any `copies`. None also where one of them
/// left it not round.
fn copy_thread<'a, K: Kernel>(
    doc: &Document<K>,
    of: &ThreadOf<'a>,
    body: BodyUid,
    copies: &[(FeatureUid, String)],
    original: &FaceName,
) -> Option<ThreadOf<'a>> {
    let stretched = doc
        .body_history(&of.steps)
        .in_place(of.by, body, copies, original)?;
    Some(ThreadOf {
        stretched: Some(stretched),
        ..copy_as_built(doc, of, copies, original)?
    })
}

/// The direction of the axis of `face`, from what is left of it on
/// whichever body has it, else from the cone `cone` cut into it.
fn axis_of<K: Kernel>(doc: &Document<K>, face: &FaceName, cone: &FaceName) -> Option<[f64; 3]> {
    let kernel = doc.kernel();
    doc.bodies().into_iter().find_map(|body| {
        let cylinder = kernel.face_cylinder(body.shape, face).ok();
        cylinder
            .map(|cylinder| cylinder.axis.direction)
            .or_else(|| Some(taper_cone(kernel, body.shape, cone)?.axis))
    })
}

/// The copy `face` as it was before the pattern or mirror that made it cut
/// a tapering thread's cone into it on `body` (mitcad#6736). (Its name's
/// pieces: see [`unsplit`].)
fn cut_wall<K: Kernel>(doc: &Document<K>, body: BodyUid, face: &FaceName) -> Option<Cylinder> {
    if let Some(wall) = doc.threaded_wall(face.feature, body, face) {
        return Some(wall.cylinder);
    }
    let output = doc.feature_result(face.feature)?.output.as_deref()?;
    let whole = unsplit(face);
    output
        .threaded_walls
        .iter()
        .find(|wall| wall.body == body && unsplit(&wall.wall) == whole)
        .map(|wall| wall.cylinder)
}

/// The names a face `role` (an end chamfer's) of thread feature `thread`
/// has on a copy of its face (mitcad#2537): the copy's own, which a
/// pattern or mirror of the thread made repeating it there
/// (`F7:thread_chamfer_low(F7:inst1(F2:side(c1)))`), or the copy of the
/// original's, which a pattern or mirror of the body copied
/// (`F7:inst1(F3:thread_chamfer_low(F2:side(c1)))`), and so on through
/// copies of copies. `thread` may be on a copy itself, put there by hand or
/// (a pattern or mirror) by the face's place (mitcad#6742): its faces there
/// are its own (`F5:thread_chamfer_low(F4:inst1(F2:side(c1)))`).
fn made_on_copy(thread: FeatureUid, role: &str, face: &FaceName) -> Vec<FaceName> {
    let own = |by: FeatureUid| FaceName::new(by, role, Some(RoleKey::Face(Box::new(face.clone()))));
    let Some(inner) = copied(face) else {
        return vec![own(thread)];
    };
    let mut names = vec![own(face.feature)];
    if face.feature != thread {
        names.push(own(thread));
    }
    for name in made_on_copy(thread, role, inner) {
        let mut wrapped = face.clone();
        wrapped.key = Some(RoleKey::Face(Box::new(name)));
        names.push(wrapped);
    }
    names
}

/// Whether two names name the same face or pieces of a split face that may
/// be the same: only two different pieces are not.
fn overlap(a: &FaceName, b: &FaceName) -> bool {
    same_face(a, b) && (a.split == b.split || a.split.is_empty() || b.split.is_empty())
}

/// Whether a listed thread is on `face` of `body`.
fn is_on(thread: &Value, body: BodyUid, face: &FaceName) -> bool {
    let read = |key: &str| thread[key].as_str();
    read("body").and_then(|b| b.parse::<BodyUid>().ok()) == Some(body)
        && read("face")
            .and_then(|f| f.parse::<FaceName>().ok())
            .is_some_and(|listed| overlap(&listed, face))
}

/// A face that `feature` (a thread feature, a hole, a pattern that put a
/// thread there) made from a face it threads: `<feature>:<role>(<face>)`.
fn derived(feature: FeatureUid, role: &str, face: &FaceName) -> FaceName {
    FaceName::new(feature, role, Some(RoleKey::Face(Box::new(face.clone()))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copied_faces::copiers;

    fn face(name: &str) -> FaceName {
        name.parse().unwrap()
    }

    #[test]
    fn copiers_name_the_features_that_copied_a_face_outermost_first() {
        let side = face("F4:side(c1)");
        assert_eq!(
            copiers(&face("F6:inst1(F4:side(c1))"), &side),
            Some(vec![FeatureUid(6)])
        );
        // A copy of a copy (a pattern of a mirror): both, the outer first.
        let twice = face("F8:inst2(F6:inst1(F4:side(c1)))");
        assert_eq!(
            copiers(&twice, &side),
            Some(vec![FeatureUid(8), FeatureUid(6)])
        );
        // The copies on the way, with what copied each on (mitcad#6635).
        assert_eq!(
            between(&twice, &side),
            [(&face("F6:inst1(F4:side(c1))"), vec![FeatureUid(8)])]
        );
        assert!(between(&face("F6:inst1(F4:side(c1))"), &side).is_empty());
        assert!(between(&twice, &face("F4:side(c2)")).is_empty());
        // The copy of a face that is itself a copy, threaded by a Thread of
        // its own: only the outer copier.
        assert_eq!(
            copiers(&twice, &face("F6:inst1(F4:side(c1))")),
            Some(vec![FeatureUid(8)])
        );
        // Not a copy of it: another face, the face itself, a face a
        // feature made from it.
        assert_eq!(copiers(&face("F6:inst1(F4:side(c2))"), &side), None);
        assert_eq!(copiers(&side, &side), None);
        assert_eq!(
            copiers(&face("F6:thread_chamfer_low(F6:inst1(F4:side(c1)))"), &side),
            None
        );
    }

    #[test]
    fn a_copys_chamfer_is_the_copiers_own_or_a_copy_of_the_threads() {
        let names = |copy: &str| -> Vec<String> {
            made_on_copy(FeatureUid(5), "thread_chamfer_low", &face(copy))
                .iter()
                .map(ToString::to_string)
                .collect()
        };
        assert_eq!(
            names("F6:inst1(F4:side(c1))"),
            [
                "F6:thread_chamfer_low(F6:inst1(F4:side(c1)))",
                "F5:thread_chamfer_low(F6:inst1(F4:side(c1)))",
                "F6:inst1(F5:thread_chamfer_low(F4:side(c1)))",
            ]
        );
        assert_eq!(
            names("F8:inst2(F6:inst1(F4:side(c1)))"),
            [
                "F8:thread_chamfer_low(F8:inst2(F6:inst1(F4:side(c1))))",
                "F5:thread_chamfer_low(F8:inst2(F6:inst1(F4:side(c1))))",
                "F8:inst2(F6:thread_chamfer_low(F6:inst1(F4:side(c1))))",
                "F8:inst2(F5:thread_chamfer_low(F6:inst1(F4:side(c1))))",
                "F8:inst2(F6:inst1(F5:thread_chamfer_low(F4:side(c1))))",
            ]
        );
    }

    #[test]
    fn a_copied_cone_stands_for_the_copy_of_the_face_it_was_cut_from() {
        let copy_of = |cone: &str| coned_copy(&face(cone)).map(|c| c.to_string());
        let wall = Some("F7:inst1(F3:hole0.wall)".to_owned());
        // The cone copied (a body's copy, a tapped hole's), or cut again by
        // the thread the mirror or pattern repeated on the copy (mitcad#5554).
        assert_eq!(copy_of("F7:inst1(F4:thread_taper(F3:hole0.wall))"), wall);
        assert_eq!(copy_of("F7:inst1(F3:thread_taper(F3:hole0.wall))"), wall);
        assert_eq!(copy_of("F7:thread_taper(F7:inst1(F3:hole0.wall))"), wall);
        // Copies of copies.
        assert_eq!(
            copy_of("F9:inst2(F7:thread_taper(F7:inst1(F3:hole0.wall)))").as_deref(),
            Some("F9:inst2(F7:inst1(F3:hole0.wall))")
        );
        assert_eq!(
            copy_of("F9:inst2(F7:inst1(F4:thread_taper(F3:hole0.wall)))").as_deref(),
            Some("F9:inst2(F7:inst1(F3:hole0.wall))")
        );
        // Each is among the names `made_on_copy` gives the copy's cone.
        for cone in [
            "F7:inst1(F4:thread_taper(F3:hole0.wall))",
            "F7:thread_taper(F7:inst1(F3:hole0.wall))",
        ] {
            let names = made_on_copy(FeatureUid(4), TAPER, &face("F7:inst1(F3:hole0.wall)"));
            assert!(names.contains(&face(cone)), "{cone}: {names:?}");
        }
        // No cone on a copy: the original's cone, a thread feature's own
        // cone on a copied face, a copied face, another copied face.
        assert_eq!(copy_of("F4:thread_taper(F3:hole0.wall)"), None);
        assert_eq!(copy_of("F8:thread_taper(F7:inst1(F3:hole0.wall))"), None);
        assert_eq!(copy_of("F7:inst1(F3:hole0.wall)"), None);
        assert_eq!(
            copy_of("F7:inst1(F4:thread_chamfer_low(F3:hole0.wall))"),
            None
        );
    }

    #[test]
    fn a_cones_pieces_and_their_copies_go_by_the_cones_one_name() {
        // The taper tool's faces all take the cone's name, so the cone and
        // a ring at a closed end are its pieces `#1` and `#0` (mitcad#5554);
        // a copy of the body wraps a piece's name with its number.
        let whole = |name: &str| unsplit(&face(name)).to_string();
        assert_eq!(
            whole("F4:thread_taper(F3:hole0.wall)#1"),
            "F4:thread_taper(F3:hole0.wall)"
        );
        assert_eq!(
            whole("F7:inst1(F4:thread_taper(F3:hole0.wall)#1)"),
            "F7:inst1(F4:thread_taper(F3:hole0.wall))"
        );
        assert_eq!(
            whole("F9:inst2(F7:inst1(F4:thread_taper(F3:hole0.wall)#0)#1)#2"),
            "F9:inst2(F7:inst1(F4:thread_taper(F3:hole0.wall)))"
        );
        assert_eq!(
            coned_copy(&unsplit(&face(
                "F7:inst1(F4:thread_taper(F3:hole0.wall)#1)"
            )))
            .map(|c| c.to_string())
            .as_deref(),
            Some("F7:inst1(F3:hole0.wall)")
        );
    }
}
