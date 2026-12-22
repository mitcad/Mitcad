// SPDX-License-Identifier: MIT
//! The `threads` query: the threads on the bodies at the timeline marker,
//! cosmetic or modelled, from thread features and tapped holes, with what a
//! view needs to draw them (cosmetic threads are drawn on their faces).
//! And the `thread_sizes` query: the size table of the panels (P9), and the
//! `thread_chamfer` query: a size's default end chamfer (mitcad#304).

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::HolePlacement;
use mitcad_model::features::hole::hole_face;
use mitcad_model::features::hole::scaled_thread_size;
use mitcad_model::features::pattern::repeated;
use mitcad_model::features::thread::{CustomSize, DEFAULT_CHAMFER_ANGLE, default_chamfer_diameter};
use mitcad_model::features::thread::{UndercutForm, undercut};
use mitcad_model::features::thread_table::{self, ThreadBasis};
use mitcad_model::features::{
    FeatureDef, FeatureEntry, PatternObjects, ThreadData, ThreadEnd, ThreadSize, ThreadStandard,
};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::internal::features::CREST_ON_FACE;
use mitcad_model::kernel::{Axis, ConeFace, Cylinder, Kernel, Plane};
use mitcad_model::parameters::ParamId;
use mitcad_model::sheet::pick::{PickedFace, parse_face};
use mitcad_model::sheet::{SheetCurveId, SheetDomainRef};
use mitcad_model::topo::{FaceName, RoleKey};

/// (length, offset, from the high end) of a partial thread.
type Part = Option<(f64, f64, bool)>;

/// What the query reads of a thread's definition.
#[derive(Clone)]
struct ThreadOf<'a> {
    entry: &'a FeatureEntry,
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
}

impl ThreadOf<'_> {
    /// The thread of a copy scaled by `factor` (a Size per Step's copy of
    /// a tapped hole, mitcad#5684): at the size the copy takes, as the copy
    /// is built ([`scaled_thread_size`]: the size of its series at or below
    /// its major diameter times the factor, a custom thread's major
    /// diameter times it at its pitch). None where no size is that small
    /// (the pattern makes no such copy of a hole) or the thread has no
    /// size.
    fn scaled(&self, factor: f64) -> Option<Self> {
        let data = self.data.as_ref()?;
        let data = scaled_thread_size(self.size.standard, self.custom, data, factor).ok()?;
        Some(Self {
            data: Some(data),
            ..self.clone()
        })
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

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait ThreadsOps<K: Kernel> {
    fn threads_json(&self) -> Value {
        self.threads_json_of(false)
    }

    /// The `threads` query; with `cosmetic`, only the threads a view draws
    /// (cosmetic ones): a modelled thread is in the geometry, and measuring
    /// its face (on the body before it, too) is what made the query cost
    /// the window 0.3-0.6 s each time it showed a design with modelled
    /// threads (mitcad#878).
    fn threads_json_of(&self, cosmetic: bool) -> Value;
}

impl<K: Kernel> ThreadsOps<K> for Document<K> {
    fn threads_json_of(&self, cosmetic: bool) -> Value {
        let params = self.parameters();
        let value = |id: Option<ParamId>| id.and_then(|id| params.value(id));
        // A size's dimensions and starts: a custom thread's of its values,
        // else the table's; the starts given, else the designation's
        // (mitcad#893).
        let sized = |size: &ThreadSize, custom: Option<&CustomSize>, starts: Option<ParamId>| {
            let data = match custom {
                Some(c) => value(Some(c.major))
                    .zip(value(Some(c.pitch)))
                    .and_then(|(major, pitch)| c.data(major, pitch).ok()),
                None => size.data().ok(),
            };
            let starts = value(starts)
                .map(|n| n.round().max(1.0) as u32)
                .or(data.as_ref().map(|d| d.starts))
                .unwrap_or(1);
            (data, starts)
        };
        let mut threads = Vec::new();
        let ok = |entry: &&FeatureEntry| self.status(entry.uid) == Some(&FeatureStatus::Ok);
        let mut copies = Copies {
            by_body: HashMap::new(),
            threaded: self
                .features()
                .filter(ok)
                .filter_map(|entry| match &entry.def {
                    FeatureDef::Thread(def) => Some(def.faces.iter()),
                    _ => None,
                })
                .flatten()
                .map(|face| (face.body, face.face.clone()))
                .collect(),
        };
        for entry in self.features().filter(ok) {
            match &entry.def {
                FeatureDef::Thread(def) => {
                    if cosmetic && def.modeled {
                        continue;
                    }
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
                    let (data, starts) = sized(&def.thread, def.custom.as_ref(), def.starts);
                    // Its undercut (mitcad#3137), the ends measured from
                    // `location`, as the feature asks the kernel for them.
                    let undercut =
                        def.undercut
                            .as_ref()
                            .filter(|_| !def.tapers())
                            .map(|u| UndercutOf {
                                form: u.form,
                                width: value(u.width),
                                ends: u.ends.low_high(def.location),
                            });
                    let of = ThreadOf {
                        entry,
                        size: def.thread.clone(),
                        data,
                        starts,
                        modeled: def.modeled,
                        part,
                        chamfer,
                        profile: (diameters, value(def.radial_clearance).unwrap_or(0.0)),
                        on_input: true,
                        tapers: def.tapers(),
                        starts_high: def.location.is_high(),
                        undercut,
                        custom: def.custom.as_ref(),
                    };
                    for face in &def.faces {
                        threads.extend(self.thread_json(&of, face.body, &face.face, false));
                    }
                    // A cosmetic thread on the copies of its faces a mirror
                    // or a pattern made that carries it (mitcad#2537), as a
                    // tapped hole's: a mirror or pattern of the thread
                    // feature, of a body after it, of copies of copies. A
                    // copy of the cylinder alone (its feature repeated
                    // without the thread) has none. A modelled thread's
                    // copies are in the geometry, and listed as before (not
                    // at all).
                    if def.modeled {
                        continue;
                    }
                    let originals: Vec<FaceName> =
                        def.faces.iter().map(|face| face.face.clone()).collect();
                    let carried = |copiers: &[FeatureUid]| {
                        copiers.iter().all(|c| carries(self, *c, entry.uid))
                    };
                    for body in self.bodies() {
                        threads.extend(self.copies_json(
                            &of,
                            body.uid,
                            &originals,
                            &carried,
                            &mut copies,
                        ));
                    }
                }
                FeatureDef::Hole(def) => {
                    let Some(thread) = def.thread.as_ref().filter(|t| !(cosmetic && t.modeled))
                    else {
                        continue;
                    };
                    // Measured from the hole's start: the low end of the wall's
                    // axis, which points into the material.
                    let part = value(thread.length)
                        .map(|length| (length, value(thread.offset).unwrap_or(0.0), false));
                    let size = thread.size();
                    let (data, starts) = sized(&size, thread.custom.as_ref(), thread.starts);
                    // Its recess (mitcad#3137), the ends measured from the
                    // hole's start (the wall's low end), so that its `end`
                    // is the deep one.
                    let undercut = thread
                        .undercut
                        .as_ref()
                        .filter(|_| !thread.tapers())
                        .map(|u| UndercutOf {
                            form: u.form,
                            width: value(u.width),
                            ends: u.ends.low_high(ThreadEnd::LowEnd),
                        });
                    let of = ThreadOf {
                        entry,
                        size,
                        data,
                        starts,
                        modeled: thread.modeled,
                        part,
                        chamfer: None,
                        profile: (None, value(thread.radial_clearance).unwrap_or(0.0)),
                        on_input: false,
                        tapers: thread.tapers(),
                        // (The hole's start, from its wall, mitcad#5137.)
                        starts_high: false,
                        undercut,
                        custom: thread.custom.as_ref(),
                    };
                    // A hole on every point of its sketch (mitcad#4777):
                    // one wall per point.
                    let count = def.count_with(|sketch| {
                        match self.feature(sketch).map(|entry| &entry.def) {
                            Some(FeatureDef::Sketch(def)) => Some(def),
                            _ => None,
                        }
                    });
                    let walls: Vec<FaceName> = (0..count)
                        .map(|i| hole_face(entry.uid, i, "wall"))
                        .collect();
                    for body in self.bodies() {
                        for wall in &walls {
                            threads.extend(self.thread_json(&of, body.uid, wall, false));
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
                            &|_: &[FeatureUid]| true,
                            &mut copies,
                        ));
                    }
                }
                // A gear's threaded bore, cosmetic (mitcad#472).
                FeatureDef::Gear(def) => {
                    let Some(mitcad_model::features::gear::Bore::Thread { thread }) = &def.bore
                    else {
                        continue;
                    };
                    let of = ThreadOf {
                        entry,
                        size: thread.clone(),
                        data: thread.data().ok(),
                        starts: 1,
                        modeled: false,
                        part: None,
                        chamfer: None,
                        profile: (None, 0.0),
                        on_input: false,
                        tapers: false,
                        starts_high: false,
                        undercut: None,
                        custom: None,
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
                    if let Some(mitcad_model::features::gear::Bore::Thread { thread }) = &def.bore {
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
                            size,
                            data,
                            starts: 1,
                            modeled: false,
                            part: None,
                            chamfer: None,
                            profile: (None, 0.0),
                            on_input: false,
                            tapers: false,
                            starts_high: false,
                            undercut: None,
                            custom: None,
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
        Value::Array(threads)
    }
}

/// What the threads query knows of copied faces (mitcad#2501,
/// mitcad#2537).
struct Copies {
    /// The copied faces of each body, and the faces of copied cones of
    /// cosmetic tapering threads, listed once for every tapped hole and
    /// cosmetic thread feature.
    by_body: HashMap<BodyUid, OnBody>,
    /// The faces thread features thread themselves: a copy among them has
    /// the thread its own feature gives it, not the original's too (a
    /// Thread put on a mirrored wall by hand).
    threaded: Vec<(BodyUid, FaceName)>,
}

/// What a body at the marker has of copies ([`copied_faces`]).
#[derive(Default)]
struct OnBody {
    /// Its faces that are copies (mitcad#2501).
    copies: Vec<FaceName>,
    /// The faces of a cosmetic tapering thread's cone on a copy of the
    /// thread's face (mitcad#5554), each with the copy of the face it
    /// stands for ([`coned_copy`]).
    cones: Vec<(FaceName, FaceName)>,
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

    /// The side of the sheet a tapped hole started on, for its wall
    /// `rebuilt` on `body` (mitcad#5764): the face the hole was placed on
    /// when `body` has it, else the front or back of the wall's panel the
    /// hole's start lay on as the hole left the body.
    fn hole_start_side(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        walls: &[FaceName],
        placement: &HolePlacement,
        rebuilt: &FaceName,
    ) -> Option<Plane>;

    /// A cosmetic thread on the copies of its faces `originals` on `body`
    /// that a mirror or a pattern made (`F7:inst1(F3:hole0.wall)`, copies
    /// of copies inside), each measured on the copy itself (mitcad#2501,
    /// mitcad#2537): those whose copying features (outermost first)
    /// `carried` accepts, and not those a thread feature threads itself.
    fn copies_json(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        originals: &[FaceName],
        carried: &dyn Fn(&[FeatureUid]) -> bool,
        known: &mut Copies,
    ) -> Vec<Value>;

    /// The face a modelled thread is on as it was before the thread, with
    /// its cylinder, while the faces the thread made from it are on the
    /// body at the marker; and for a tapped hole's wall, whether the hole
    /// starts at the high end of the cylinder's axis (mitcad#5137).
    fn face_before(&self, of: &ThreadOf<'_>, body: BodyUid, face: &FaceName) -> Option<FaceBefore>;

    /// A cosmetic tapering thread on `copy`, a mirror's or a pattern's copy
    /// on `body` of its face `original` (mitcad#5546): the original's span
    /// on its cone, carried over to the copy. The cone took both faces
    /// along the thread's part, and the copy is the original moved or
    /// mirrored, so what is left of the copy at the marker is the image of
    /// what is left of the original, its cylinder's axis the image of the
    /// original's: each point of the span keeps its place along that axis.
    /// None when either is not at the marker, or they are no images of
    /// each other (another length or radius).
    fn coned_copy_span(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        copy: &FaceName,
        original: &FaceName,
    ) -> Option<CopiedSpan>;

    /// A cosmetic tapering thread over the whole of its face `original`,
    /// on `copy`, a mirror's or a pattern's copy of that face on `body` of
    /// which only the copy of the thread's cone is at the marker, its face
    /// `cone` (mitcad#5554): the cone is wider than the face all along, so
    /// it took all of the original and of the copy. The original's entry,
    /// named by the copy, with its `start` and `end` carried over through
    /// the cones: the copy's cone is the image of the original's, apex and
    /// axis (where the radius grows) alike, so each point of the span
    /// keeps its distance from the apex along the axis. None when either
    /// cone is not at the marker or not a cone, or the two are no images
    /// of each other (another angle).
    fn whole_coned_copy(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        copy: &FaceName,
        cone: &FaceName,
        original: &FaceName,
    ) -> Option<Value>;
}

/// A copy's span ([`ThreadsLocal::coned_copy_span`]): its `start`, its
/// `end`, and the original's `taper_from_end`.
type CopiedSpan = (Value, Value, Option<Value>);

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
        carried: &dyn Fn(&[FeatureUid]) -> bool,
        known: &mut Copies,
    ) -> Vec<Value> {
        let Copies { by_body, threaded } = known;
        let on: &OnBody = by_body.entry(body).or_insert_with(|| {
            self.body_shape(body)
                .map(|shape| copied_faces(self.kernel(), shape))
                .unwrap_or_default()
        });
        let own = |copy: &FaceName| {
            threaded
                .iter()
                .any(|(on, face)| *on == body && same_face(face, copy))
        };
        let mut listed: Vec<Value> = on
            .copies
            .iter()
            .filter(|copy| {
                originals
                    .iter()
                    .any(|original| copiers(copy, original).is_some_and(|by| carried(&by)))
            })
            .filter(|copy| !own(copy))
            .filter_map(|copy| {
                // A copy a pattern scaled (a Size per Step's, mitcad#5684)
                // has the thread of the size it takes, as the copy of a
                // tapped hole is built; a copy moved, turned or mirrored
                // the original's.
                let factor = originals
                    .iter()
                    .find_map(|original| copy_factor(self, copy, original))
                    .unwrap_or(1.0);
                let mut thread = if (factor - 1.0).abs() <= UNSCALED {
                    self.thread_json(of, body, copy, true)?
                } else {
                    self.thread_json(&of.scaled(factor)?, body, copy, true)?
                };
                // A cosmetic tapering thread's cone takes the copy's face
                // along the thread's part too (mitcad#5546): what is left
                // of it lies past the cone, so the copy has the original's
                // span, carried over to it.
                let coned = of.tapers && !of.modeled;
                let span = originals
                    .iter()
                    .find(|original| copiers(copy, original).is_some())
                    .filter(|_| coned)
                    .and_then(|original| self.coned_copy_span(of, body, copy, original));
                if let Some((start, end, from_end)) = span {
                    thread["start"] = start;
                    thread["end"] = end;
                    if let Some(from_end) = from_end {
                        thread["taper_from_end"] = from_end;
                    }
                }
                Some(thread)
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
                    || on.copies.iter().any(|c| same_face(c, copy))
                    || own(copy)
                    || !made_on_copy(of.entry.uid, TAPER, copy)
                        .iter()
                        .any(|name| same_face(name, cone))
                {
                    continue;
                }
                let Some(original) = originals
                    .iter()
                    .find(|original| copiers(copy, original).is_some_and(|by| carried(&by)))
                else {
                    continue;
                };
                seen.push(copy);
                listed.extend(self.whole_coned_copy(of, body, copy, cone, original));
            }
        }
        listed
    }

    fn whole_coned_copy(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        copy: &FaceName,
        cone: &FaceName,
        original: &FaceName,
    ) -> Option<Value> {
        use mitcad_vec3::{add_scaled, dot, sub, unit};
        let kernel = self.kernel();
        let cone_on = |on: BodyUid, face: &FaceName| taper_cone(kernel, self.body_shape(on)?, face);
        // The original's entry, measured on its face as it was before the
        // thread (mitcad#5137), and its cone at the marker.
        let made = derived(of.entry, TAPER, original);
        let (mut thread, from) = self.bodies().into_iter().find_map(|b| {
            let from = cone_on(b.uid, &made)?;
            Some((self.thread_json(of, b.uid, original, false)?, from))
        })?;
        let to = cone_on(body, cone)?;
        // A mirror's or a pattern's copy is the original moved or mirrored:
        // the same angle, the material on the same side. (A scaled copy is
        // not.)
        const SAME: f64 = 1e-6;
        if (to.half_angle - from.half_angle).abs() > SAME || to.internal != from.internal {
            return None;
        }
        let (apex, along) = (from.apex, unit(from.axis)?);
        let (image, onto) = (to.apex, unit(to.axis)?);
        let carried = |point: &Value| -> Option<Value> {
            let p = [point[0].as_f64()?, point[1].as_f64()?, point[2].as_f64()?];
            Some(json!(add_scaled(image, onto, dot(sub(p, apex), along))))
        };
        let (start, end) = (carried(&thread["start"])?, carried(&thread["end"])?);
        thread["body"] = json!(body);
        thread["face"] = json!(copy);
        thread["start"] = start;
        thread["end"] = end;
        Some(thread)
    }

    fn coned_copy_span(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        copy: &FaceName,
        original: &FaceName,
    ) -> Option<CopiedSpan> {
        use mitcad_vec3::{add_scaled, dot, sub, unit};
        let kernel = self.kernel();
        // What the cone left of a face at the marker.
        let left = |on: BodyUid, face: &FaceName| {
            let shape = self.body_shape(on)?;
            let found = find_face(kernel, shape, face)?;
            kernel.face_cylinder(shape, &found).ok()
        };
        let on_copy = left(body, copy)?;
        let (on_original, thread) = self.bodies().into_iter().find_map(|b| {
            let on_original = left(b.uid, original)?;
            Some((on_original, self.thread_json(of, b.uid, original, false)?))
        })?;
        // A mirror's or a pattern's copy is the original moved or mirrored,
        // with its cylinder's axis: the same length and radius. (A scaled
        // copy, or one a later feature cut otherwise, is not.)
        const SAME: f64 = 1e-6;
        if (on_copy.length - on_original.length).abs() > SAME
            || (on_copy.radius - on_original.radius).abs() > SAME
        {
            return None;
        }
        let (from, along) = (on_original.axis.origin, unit(on_original.axis.direction)?);
        let (to, onto) = (on_copy.axis.origin, unit(on_copy.axis.direction)?);
        let carried = |point: &Value| -> Option<Value> {
            let p = [point[0].as_f64()?, point[1].as_f64()?, point[2].as_f64()?];
            Some(json!(add_scaled(to, onto, dot(sub(p, from), along))))
        };
        Some((
            carried(&thread["start"])?,
            carried(&thread["end"])?,
            thread.get("taper_from_end").cloned(),
        ))
    }

    fn thread_json_from(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        face: &FaceName,
        copy: bool,
        start: Option<&Plane>,
    ) -> Option<Value> {
        let shape = self.body_shape(body)?;
        let kernel = self.kernel();
        let entry = of.entry;
        let size = &of.size;
        let data = of.data.clone()?;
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
        let at_marker = find_face(kernel, shape, face).map(|found| {
            let cylinder = kernel.face_cylinder(shape, &found).ok();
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
        let spans = of.undercut.is_none()
            && !coned
            && at_marker.as_ref().is_some_and(|(_, cylinder)| {
                !of.modeled || cylinder.as_ref().is_some_and(|c| !crest_off(of, &data, c))
            });
        // The face the thread is on, its cylinder, and whether that face
        // lost the ends the chamfers took (measured on the body at the
        // marker) or not (as it was before the thread). Without the face as
        // it was (a result stored before mitcad#628 has no wall of a part),
        // the face at the marker is measured.
        let before = if spans {
            None
        } else {
            self.face_before(of, body, face)
        };
        let (face, cylinder, trimmed, hole_start_high) = match (before, at_marker) {
            (Some((found, cylinder, start_high)), _) => (found, cylinder, false, start_high),
            (None, Some((found, cylinder))) => (found, cylinder, true, None),
            (None, None) => return None,
        };
        let cylinder = match start {
            Some(plane) => cylinder.map(|c| started_at(c, plane)),
            None => cylinder,
        };
        let face = &face;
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
            "face": face,
            "standard": size.standard,
            "designation": data.designation,
            "class": size.class,
            "right_handed": size.right_handed,
            "modeled": of.modeled,
            "major_diameter": data.major,
            "minor_diameter": data.minor,
            "pitch": data.pitch,
        });
        // A custom thread's basis (mitcad#4503); its designation and class
        // are the ones above; its basic pitch diameter.
        if size.standard == ThreadStandard::Custom {
            thread["basis"] = json!(data.family);
            thread["pitch_diameter"] = json!(data.pitch_diameter);
        }
        // A taper pipe thread's taper on the diameter (mitcad#733).
        if let Some(taper) = data.taper.filter(|_| of.tapers) {
            thread["taper"] = json!(taper.per_length);
        }
        // A multi-start thread's starts and lead (mitcad#893).
        if of.starts > 1 {
            thread["starts"] = json!(of.starts);
            thread["lead"] = json!(data.pitch * f64::from(of.starts));
        }
        // A tapped hole's thread along part of its wall: its depth from the
        // hole's start, as the hole's callout gives it (mitcad#3310: the
        // drawing sheet's callouts read it here).
        if let (FeatureDef::Hole(_), Some((length, offset, false))) = (&entry.def, of.part) {
            thread["depth"] = json!(offset + length);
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
                Some((angle, diameter)) => {
                    let depth = if of.modeled {
                        // From the chamfer's diameter at the end to the
                        // crest, which the cut profile leaves.
                        let (crest, root) = profile_diameters(of, &data, cylinder.internal);
                        let diameter = diameter.unwrap_or_else(|| {
                            default_chamfer_diameter(&data, cylinder.internal, Some(root))
                        });
                        (crest - diameter).abs() / 2.0 / angle.tan()
                    } else {
                        let diameter = diameter.unwrap_or_else(|| {
                            default_chamfer_diameter(&data, cylinder.internal, None)
                        });
                        (cylinder.radius - diameter / 2.0).abs() / angle.tan()
                    };
                    // On a copy, the chamfer's faces are the copy's own
                    // (mitcad#2537).
                    let made = |role: &str| {
                        if copy {
                            made_on_copy(entry.uid, role, face)
                                .iter()
                                .any(|name| has_face(kernel, shape, name))
                        } else {
                            has_face(kernel, shape, &derived(entry, role, face))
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
            let (from, to) = (from.max(low) - base, to.min(whole - high) - base);
            let at = |t: f64| -> [f64; 3] {
                std::array::from_fn(|i| cylinder.axis.origin[i] + t * cylinder.axis.direction[i])
            };
            thread["internal"] = json!(cylinder.internal);
            thread["radius"] = json!(cylinder.radius);
            // A tapering thread's diameters where it starts and its gauge
            // plane (mitcad#4653): a drawing's lines start from those, and
            // a dimension of them measures the major diameter there.
            if let Some(taper) = data.taper.filter(|_| of.tapers) {
                let (start_major, start_minor) = of
                    .profile
                    .0
                    .or_else(|| {
                        data.taper_start(cylinder.internal)
                            .map(|(major, minor, _)| (major, minor))
                    })
                    .unwrap_or((data.major, data.minor));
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
                            let before = self.body_before(entry.uid, body)?;
                            free_end_high(kernel, before, &cylinder, data.pitch)
                        })
                        .unwrap_or(of.starts_high),
                };
                thread["taper_from_end"] = json!(from_high);
            }
            thread["start"] = json!(at(from));
            thread["end"] = json!(at(to));
        }
        Some(thread)
    }

    fn face_before(&self, of: &ThreadOf<'_>, body: BodyUid, face: &FaceName) -> Option<FaceBefore> {
        let shape = self.body_shape(body)?;
        let kernel = self.kernel();
        let entry = of.entry;
        if of.on_input {
            // A thread feature's face is on the body before the feature
            // (mitcad#433); the faces the feature made from it stand in its
            // place.
            let before = self.body_before(entry.uid, body)?;
            let found = find_face(kernel, before, face)?;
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
            .any(|role| has_face(kernel, shape, &derived(entry, role, &found)));
            if !made {
                return None;
            }
            let cylinder = kernel.face_cylinder(before, &found).ok();
            Some((found, cylinder, None))
        } else {
            // A tapped hole makes its wall in the same step as the thread,
            // so no body before the hole has it: the hole measured it
            // before cutting the thread (mitcad#436, mitcad#628), a wall
            // with a recess too (mitcad#3137), or with a cosmetic tapering
            // thread's cone (mitcad#5137). Its thread faces stand in its
            // place, or the recess's or the cone's of a cosmetic thread.
            let wall = self.threaded_wall(entry.uid, body, face)?;
            let made = ["thread", "thread_undercut", "thread_taper"]
                .into_iter()
                .any(|role| has_face(kernel, shape, &derived(entry, role, face)));
            if !made {
                return None;
            }
            Some((face.clone(), Some(wall.cylinder), Some(wall.start_high)))
        }
    }

    fn rebuilt_walls_json(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        walls: &[FaceName],
        placement: &HolePlacement,
    ) -> Vec<Value> {
        if of.modeled || of.tapers || of.undercut.is_some() {
            return Vec::new();
        }
        let Some(shape) = self.body_shape(body) else {
            return Vec::new();
        };
        let kernel = self.kernel();
        if walls
            .iter()
            .any(|wall| find_face(kernel, shape, wall).is_some())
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
            let start = self.hole_start_side(of, body, walls, placement, &wall);
            threads.extend(self.thread_json_from(of, body, &wall, false, start.as_ref()));
        }
        threads
    }

    fn hole_start_side(
        &self,
        of: &ThreadOf<'_>,
        body: BodyUid,
        walls: &[FaceName],
        placement: &HolePlacement,
        rebuilt: &FaceName,
    ) -> Option<Plane> {
        let shape = self.body_shape(body)?;
        let kernel = self.kernel();
        // The face the hole was placed on, where the sheet keeps it (a
        // panel's front or back keeps its name through Unfold and Refold).
        let placed = match placement {
            HolePlacement::Face { face, .. } | HolePlacement::FaceOffsets { face, .. } => {
                Some(face)
            }
            _ => None,
        };
        if let Some(plane) = placed
            .and_then(|face| find_face(kernel, shape, face))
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
        let made = self.body_after(of.entry.uid, body)?;
        let starts: Vec<[f64; 3]> = walls
            .iter()
            .filter_map(|wall| {
                let found = find_face(kernel, made, wall)?;
                let cylinder = kernel.face_cylinder(made, &found).ok()?;
                let high = self
                    .threaded_wall(of.entry.uid, body, wall)
                    .is_some_and(|w| w.start_high);
                Some(if high {
                    axis_end(&cylinder)
                } else {
                    cylinder.axis.origin
                })
            })
            .collect();
        let cap = caps.iter().find(|cap| {
            kernel.face_plane(made, cap).is_ok_and(|plane| {
                starts
                    .iter()
                    .any(|start| off_plane(*start, &plane) <= ON_START_SIDE)
            })
        })?;
        kernel.face_plane(shape, cap).ok()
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
/// the thread feature finds it (mitcad#272).
fn find_face<K: Kernel>(kernel: &K, shape: &K::Shape, face: &FaceName) -> Option<FaceName> {
    if kernel.count_faces(shape, face).ok()? > 0 {
        return Some(face.clone());
    }
    mitcad_model::internal::features::find_face(kernel, shape, face).ok()?
}

fn has_face<K: Kernel>(kernel: &K, shape: &K::Shape, face: &FaceName) -> bool {
    kernel.count_faces(shape, face).is_ok_and(|n| n > 0)
}

/// `face` without the piece numbers of splits, its own and those of the
/// faces its name wraps (the copy of a piece, `F7:inst1(F4:thread_taper(
/// F3:hole0.wall)#1)`, is `F7:inst1(F4:thread_taper(F3:hole0.wall))`).
fn unsplit(face: &FaceName) -> FaceName {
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
fn taper_cone<K: Kernel>(kernel: &K, shape: &K::Shape, face: &FaceName) -> Option<ConeFace> {
    if let Some(found) = find_face(kernel, shape, face)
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
/// lists no faces.
fn copied_faces<K: Kernel>(kernel: &K, shape: &K::Shape) -> OnBody {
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
        if let Some(copy) = coned_copy(&cone)
            && !on.cones.iter().any(|(listed, _)| *listed == cone)
        {
            on.cones.push((cone, copy));
        }
        if copied(&face).is_some() && !on.copies.contains(&face) {
            on.copies.push(face);
        }
    }
    on.copies.sort_by_cached_key(ToString::to_string);
    on.cones
        .sort_by_cached_key(|(cone, copy)| (copy.to_string(), cone.to_string()));
    on
}

/// The role of a cosmetic tapering thread's cone (mitcad#733), named after
/// the face it threads: `<thread>:thread_taper(<face>)`.
const TAPER: &str = "thread_taper";

/// The face a cosmetic tapering thread's cone `cone` was cut from.
fn taper_of(cone: &FaceName) -> Option<&FaceName> {
    match &cone.key {
        Some(RoleKey::Face(face)) if cone.role == TAPER => Some(face),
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
    if let Some(inner) = copied(cone) {
        let under = coned_copy(inner).or_else(|| taper_of(inner).cloned())?;
        let mut copy = cone.clone();
        copy.key = Some(RoleKey::Face(Box::new(under)));
        return Some(copy);
    }
    let face = taper_of(cone)?;
    (copied(face).is_some() && face.feature == cone.feature).then(|| face.clone())
}

/// The face a copy's name wraps (`<feature>:inst<k>(<face>)`); None for a
/// face that is no copy.
fn copied(face: &FaceName) -> Option<&FaceName> {
    // (`copy<cell>` for a grid's copy named by its cell, mitcad#2694.)
    let instance = mitcad_model::transform::is_copy_role(&face.role);
    match &face.key {
        Some(RoleKey::Face(inner)) if instance => Some(inner),
        _ => None,
    }
}

/// The features whose copies took `original` to `copy`, outermost first:
/// the `inst<k>` wrappers around it in the copy's name, those of patterns
/// of patterns too (a copy of a copy of the face, mitcad#2537); None when
/// `copy` is no copy of it, whatever pieces a split made of either.
fn copiers(copy: &FaceName, original: &FaceName) -> Option<Vec<FeatureUid>> {
    let mut by = Vec::new();
    let mut face = copy;
    while let Some(inner) = copied(face) {
        by.push(face.feature);
        if same_face(inner, original) {
            return Some(by);
        }
        face = inner;
    }
    None
}

/// How far from 1 a copy's factor is taken as no scale (mitcad#5684): a
/// rigid motion's rounding.
const UNSCALED: f64 = 1e-9;

/// The factor `copy`, a copy of `original`, is scaled by (mitcad#5684):
/// that of each copy around it (a Size per Step's, a pattern's `scale`),
/// multiplied ([`Document::copy_scale`], 1 for a copier that keeps no
/// such element); None when `copy` is no copy of it.
fn copy_factor<K: Kernel>(doc: &Document<K>, copy: &FaceName, original: &FaceName) -> Option<f64> {
    let mut factor = 1.0;
    let mut face = copy;
    while let Some(inner) = copied(face) {
        factor *= doc.copy_scale(face.feature, &face.role).unwrap_or(1.0);
        if same_face(inner, original) {
            return Some(factor);
        }
        face = inner;
    }
    None
}

/// Whether the copies mirror or pattern `copier` makes carry thread
/// feature `thread` (mitcad#2537): it repeats the thread among its
/// features (or a pattern or mirror among them repeats it), or it copies
/// bodies or faces after the thread, which have it. The copy of a face
/// whose feature was repeated without the thread has none.
fn carries<K: Kernel>(doc: &Document<K>, copier: FeatureUid, thread: FeatureUid) -> bool {
    let Some(entry) = doc.feature(copier) else {
        return false;
    };
    match repeated(&entry.def) {
        Some((PatternObjects::Features { features }, _)) => features
            .iter()
            .any(|feature| *feature == thread || carries(doc, *feature, thread)),
        Some(_) => {
            let at = |uid: FeatureUid| doc.features().position(|entry| entry.uid == uid);
            at(thread).zip(at(copier)).is_some_and(|(t, c)| t < c)
        }
        None => false,
    }
}

/// The names a face `role` (an end chamfer's) of thread feature `thread`
/// has on a copy of its face (mitcad#2537): the copy's own, which a
/// pattern or mirror of the thread made repeating it there
/// (`F7:thread_chamfer_low(F7:inst1(F2:side(c1)))`), or the copy of the
/// original's, which a pattern or mirror of the body copied
/// (`F7:inst1(F3:thread_chamfer_low(F2:side(c1)))`), and so on through
/// copies of copies.
fn made_on_copy(thread: FeatureUid, role: &str, face: &FaceName) -> Vec<FaceName> {
    let own = |by: FeatureUid| FaceName::new(by, role, Some(RoleKey::Face(Box::new(face.clone()))));
    let Some(inner) = copied(face) else {
        return vec![own(thread)];
    };
    let mut names = vec![own(face.feature)];
    for name in made_on_copy(thread, role, inner) {
        let mut wrapped = face.clone();
        wrapped.key = Some(RoleKey::Face(Box::new(name)));
        names.push(wrapped);
    }
    names
}

/// Whether two names name the same face, whatever pieces a split made of
/// it.
fn same_face(a: &FaceName, b: &FaceName) -> bool {
    a.feature == b.feature && a.role == b.role && a.key == b.key
}

/// A face a thread feature made from a face it threads:
/// `<feature>:<role>(<face>)`.
fn derived(entry: &FeatureEntry, role: &str, face: &FaceName) -> FaceName {
    FaceName::new(entry.uid, role, Some(RoleKey::Face(Box::new(face.clone()))))
}

/// The `thread_sizes` query (P9, P11): the size table of the Hole and
/// Thread panels, every standard (or the one asked for), ISO metric first
/// and the default.
pub(super) fn thread_sizes_json(standard: Option<ThreadStandard>) -> Value {
    let mut standards: Vec<Value> = ThreadStandard::ALL
        .into_iter()
        .filter(|s| standard.is_none_or(|wanted| wanted == *s))
        .map(|s| {
            let sizes: Vec<Value> = thread_table::sizes(s)
                .into_iter()
                .map(|size| {
                    // A taper pipe thread's tap drill (mitcad#733).
                    let drill = size
                        .designations
                        .last()
                        .and_then(|d| thread_table::lookup(s, d).ok())
                        .and_then(|data| data.tap_drill());
                    let mut entry = json!({"size": size.size, "major_diameter": size.major,
                           "designations": size.designations});
                    if let Some(drill) = drill {
                        entry["tap_drill"] = json!(drill);
                    }
                    entry
                })
                .collect();
            let (external, internal) = thread_table::classes(s);
            json!({
                "standard": s,
                "title": s.title(),
                "default": s == ThreadStandard::default(),
                "sizes": sizes,
                "classes_external": external,
                "classes_internal": internal,
                "default_class_external": s.default_class(false),
                "default_class_internal": s.default_class(true),
            })
        })
        .collect();
    // A custom thread (mitcad#893) last: no sizes and no classes, its major
    // diameter and pitch given; the standards it may be based on, each
    // with its title and its classes, the first the default (mitcad#4503).
    if standard.is_none_or(|wanted| wanted == ThreadStandard::Custom) {
        let custom = ThreadStandard::Custom;
        let bases: Vec<Value> = ThreadBasis::ALL
            .into_iter()
            .map(|basis| {
                let s = basis.standard();
                let (external, internal) = thread_table::classes(s);
                json!({
                    "basis": basis,
                    "title": s.title(),
                    "classes_external": external,
                    "classes_internal": internal,
                    "designation_prefix": basis.designation_prefix(),
                })
            })
            .collect();
        standards.push(json!({
            "standard": custom,
            "title": custom.title(),
            "default": false,
            "custom": true,
            "sizes": [],
            "classes_external": [],
            "classes_internal": [],
            "default_class_external": custom.default_class(false),
            "default_class_internal": custom.default_class(true),
            "bases": bases,
        }));
    }
    json!({"standards": standards})
}

/// The `thread_chamfer` query (mitcad#304): a thread size's default end
/// chamfer, for the Thread panel's fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ThreadChamferQuery {
    #[serde(default)]
    standard: ThreadStandard,
    #[serde(default)]
    designation: String,
    #[serde(default)]
    internal: bool,
    /// A custom thread's basis (mitcad#4503; ISO metric without).
    #[serde(default)]
    basis: ThreadBasis,
    /// A custom thread's major diameter and pitch (mitcad#893).
    #[serde(default)]
    major: Option<f64>,
    #[serde(default)]
    pitch: Option<f64>,
}

pub(super) fn thread_chamfer_json(query: &ThreadChamferQuery) -> Result<Value, ApiError> {
    let data = if query.standard == ThreadStandard::Custom {
        let (Some(major), Some(pitch)) = (query.major, query.pitch) else {
            return Err(ApiError(
                "a custom thread's chamfer needs its `major` diameter and `pitch`".to_owned(),
            ));
        };
        ThreadData::custom_on(query.basis, major, pitch, "").map_err(ApiError)?
    } else {
        thread_table::lookup(query.standard, &query.designation).map_err(ApiError)?
    };
    Ok(json!({
        "diameter": default_chamfer_diameter(&data, query.internal, None),
        "angle": DEFAULT_CHAMFER_ANGLE.to_degrees(),
    }))
}

/// The `thread_undercut` query (mitcad#3137): a size's undercut from the
/// public tables (`features::thread::undercut`), on a shaft or in a hole
/// (`internal`), of its `form`, for the Thread and Hole panels' fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ThreadUndercutQuery {
    #[serde(default)]
    standard: ThreadStandard,
    #[serde(default)]
    designation: String,
    #[serde(default)]
    internal: bool,
    #[serde(default)]
    form: UndercutForm,
    /// A custom thread's basis (mitcad#4503; ISO metric without).
    #[serde(default)]
    basis: ThreadBasis,
    /// A custom thread's major diameter and pitch (mitcad#893).
    #[serde(default)]
    major: Option<f64>,
    #[serde(default)]
    pitch: Option<f64>,
}

/// The `thread_undercut` query: the table row's `width`, `diameter`,
/// `radius` and `clear_width` (mm) and the transition's `angle` (degrees
/// to the axis); refused in words for a size the tables have no row for.
pub(super) fn thread_undercut_json(query: &ThreadUndercutQuery) -> Result<Value, ApiError> {
    let data = if query.standard == ThreadStandard::Custom {
        let (Some(major), Some(pitch)) = (query.major, query.pitch) else {
            return Err(ApiError(
                "a custom thread's undercut needs its `major` diameter and `pitch`".to_owned(),
            ));
        };
        ThreadData::custom_on(query.basis, major, pitch, "").map_err(ApiError)?
    } else {
        thread_table::lookup(query.standard, &query.designation).map_err(ApiError)?
    };
    if !matches!(
        query.standard,
        ThreadStandard::IsoMetric | ThreadStandard::Custom
    ) {
        return Err(ApiError(
            "the undercut tables are for metric threads".to_owned(),
        ));
    }
    let (Some(size), Some(row)) = (
        undercut::table_size(&data, query.internal, query.form),
        undercut::undercut_row(data.pitch, query.internal, query.form),
    ) else {
        return Err(ApiError(
            "the undercut tables have no row for this thread's pitch and form".to_owned(),
        ));
    };
    Ok(json!({
        "width": size.width,
        "diameter": size.diameter,
        "radius": size.radius,
        "clear_width": row.clear_width,
        "angle": size.angle.to_degrees(),
    }))
}

/// The `cam_thread_standard` query (mitcad#2782): a standard thread's
/// numbers for Turn Threading, outside or in a bore (`inside`), a taper's
/// X2 over `length` (its standard length when left out), the depth left out
/// at `pitch` (the standard's when left out) for a tool of `tool_angle`
/// (the form's when left out) and, a partial-profile insert, `tip_radius`.
/// Without `designation` (mitcad#3641), a thread typed without a standard:
/// only the depths at `pitch`, as the generation takes them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CamThreadStandardQuery {
    #[serde(default)]
    standard: ThreadStandard,
    #[serde(default)]
    designation: Option<String>,
    #[serde(default)]
    inside: bool,
    #[serde(default)]
    length: Option<f64>,
    #[serde(default)]
    pitch: Option<f64>,
    #[serde(default)]
    tool_angle: Option<f64>,
    #[serde(default)]
    tip_radius: Option<f64>,
}

/// The `cam_thread_standard` query: refused in words for a size the table
/// does not have, a multi-start thread or a thread of a size of its own;
/// a depth the generation would refuse (a partial-profile insert it has no
/// correction for, a tip radius below zero) is left out, with
/// `depth_problem` saying why, so that the size and the taper still answer.
pub(super) fn cam_thread_standard_json(query: &CamThreadStandardQuery) -> Result<Value, ApiError> {
    use mitcad_model::cam::threading::{ThreadCut, auto_depth};
    if query.length.is_some_and(|l| !(l.is_finite() && l > 0.0)) {
        return Err(ApiError("A thread's length must be above zero.".to_owned()));
    }
    // The depth left out, as the generation works it out, or why it is not
    // known.
    let depth = |form, pitch, angle| {
        if query
            .tip_radius
            .is_some_and(|r| !(r.is_finite() && r >= 0.0))
        {
            return Err("The Insert Tip Radius must be zero or more.".to_owned());
        }
        auto_depth(form, pitch, query.inside, angle, query.tip_radius)
    };
    let Some(designation) = &query.designation else {
        // No standard (mitcad#3641): the pitch's depths for the insert.
        let pitch = query
            .pitch
            .filter(|p| p.is_finite() && *p > 0.0)
            .ok_or_else(|| ApiError("Give the thread's pitch.".to_owned()))?;
        let mut value = json!({
            "full_depth": auto_depth(None, pitch, query.inside, 60.0, None).map_err(ApiError)?,
        });
        match depth(None, pitch, query.tool_angle.unwrap_or(60.0)) {
            Ok(d) => value["depth"] = json!(d),
            Err(problem) => value["depth_problem"] = json!(problem),
        }
        return Ok(value);
    };
    let cut = ThreadCut::lookup(query.standard, designation, query.inside, query.length)
        .map_err(ApiError)?;
    let pitch = query
        .pitch
        .filter(|p| p.is_finite() && *p > 0.0)
        .unwrap_or(cut.pitch);
    let mut value = json!({
        "designation": cut.designation,
        "form": cut.form.id(),
        "angle": cut.form.angle(),
        "pitch": cut.pitch,
        "diameter": cut.diameter,
        "diameter_end": cut.diameter_end,
        "length": cut.length,
        "taper": cut.taper,
        "full_depth": cut.form.depth(pitch, query.inside),
    });
    match depth(
        Some(cut.form),
        pitch,
        query.tool_angle.unwrap_or(cut.form.angle()),
    ) {
        Ok(d) => value["depth"] = json!(d),
        Err(problem) => value["depth_problem"] = json!(problem),
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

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
                "F6:inst1(F5:thread_chamfer_low(F4:side(c1)))",
            ]
        );
        assert_eq!(
            names("F8:inst2(F6:inst1(F4:side(c1)))"),
            [
                "F8:thread_chamfer_low(F8:inst2(F6:inst1(F4:side(c1))))",
                "F8:inst2(F6:thread_chamfer_low(F6:inst1(F4:side(c1))))",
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
