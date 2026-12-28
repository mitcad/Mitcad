// SPDX-License-Identifier: MIT
//! What goes with a placed piping component (mitcad#7161;
//! `reference/build.md`, "Piping"): the matching flange, the gasket between
//! and the bolts with their nuts, the weld seam of two welded ends, and the
//! free end a line goes on from.
//!
//! The gasket and the second flange are placed by their ends as any piping
//! component is. A bolt and its nut go in each hole of the bolt circle that
//! the flange's end gives: the bolt's head bears on the first flange's back,
//! the nut on the second's, on a washer where a library has one. They come
//! from the component libraries on this computer, by the standards the
//! libraries give their components and the threads and lengths of their rows
//! ([`mitcad_model::fasteners`]): the shortest screw that is as long as the
//! grip and the nut. What no library has is left out and told.

use std::collections::BTreeMap;

use crate::geometry::{dot, frame, inverse, sub};
use crate::parts::{PartsBuild, as_input};
use crate::piping::{NextEnd, SetItem, at_end};
use crate::place::{add_feature, refuse};
use mitcad_model::expr::Unit;
use mitcad_model::fasteners::{BoltThread, FastenerKind, FastenerRow, fastener_length};
use mitcad_model::features::joint::RelativeFrame;
use mitcad_model::features::weld::{WeldBead, WeldDef, WeldSides, WeldType, widest_gap};
use mitcad_model::features::{
    FeatureDef, FrameOverride, GeomRef, JointDef, JointOrigin, MountThreadSide, OccurrencePath,
    PortBolts, PortJoint, ValueInput,
};
use mitcad_model::ids::{BodyUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::build::value_in;
use mitcad_model::internal::joints::{alignment, frame_parts};
use mitcad_model::joints::{JointKind, SlideAxis};
use mitcad_model::kernel::Kernel;
use mitcad_model::library::InstalledLibrary;
use mitcad_model::links::first_path;
use mitcad_model::pipe_fit::{DepthKind, PipeEnd, depth, fit};
use mitcad_model::piping_parts::PipeShape;
use mitcad_model::{
    Document, FeatureStatus, InsertOptions, Inserted, LibraryPart, ModelError, MountInput,
    OccurrenceLink, ParamId, PlacedEnd,
};

/// How far from a gasket's face the flange on its other side is looked for,
/// mm.
const GASKET_REACH: f64 = 50.0;

/// The best gasket so far: how far its thickness is from the wanted one and
/// the thickness (mm), its library part, its options' values and its end.
type GasketFound = (f64, f64, LibraryPart, BTreeMap<String, ValueInput>, String);

/// How far off one axis two joined ends may be, mm.
const ON_AXIS: f64 = 0.01;

/// Two ends this far apart, mm, or nearer meet: a weld seam has no root gap
/// to fill.
const NO_GAP: f64 = 0.01;

/// How squarely two joined ends face each other: the least cosine between
/// one's way out and the other's turned back.
const OPPOSED: f64 = 0.999;

/// What a flange was placed with.
#[derive(Debug, Clone, Default)]
pub(crate) struct FlangeSet {
    pub items: Vec<SetItem>,
    pub left_out: Vec<String>,
    /// The occurrences to the matching flange, from which the line goes on.
    pub last: Option<Vec<OccurrenceUid>>,
    /// How far apart the two flanges' faces are, mm.
    pub thickness: f64,
}

fn part_of(library: &InstalledLibrary, component: &str, row: &str) -> LibraryPart {
    LibraryPart {
        library: library.id.clone(),
        url: library.url.clone(),
        rev: library.rev.clone(),
        component: component.to_owned(),
        config: Some(row.to_owned()),
        standard: String::new(),
        part: None,
    }
}

/// The rows of the bolts, nuts or washers of the libraries, each with its
/// thread.
fn fasteners(
    libraries: &[InstalledLibrary],
    kind: FastenerKind,
) -> impl Iterator<Item = (BoltThread, &FastenerRow, LibraryPart)> {
    libraries.iter().flat_map(move |library| {
        library.components.iter().flat_map(move |component| {
            let fastener = component.fastener.as_ref().filter(|f| f.kind == kind);
            fastener
                .into_iter()
                .flat_map(|fastener| &fastener.rows)
                .filter_map(move |row| {
                    let thread = BoltThread::of(&row.thread)?;
                    Some((thread, row, part_of(library, &component.id, &row.row)))
                })
        })
    })
}

/// The shortest screw of a thread that is `needed` long, mm; `Err(true)`
/// when there are screws of the thread and none is long enough.
fn screw_for(
    libraries: &[InstalledLibrary],
    thread: &BoltThread,
    needed: f64,
) -> Result<LibraryPart, bool> {
    let mut best: Option<(f64, LibraryPart)> = None;
    let mut short = false;
    for (own, row, part) in fasteners(libraries, FastenerKind::Screw) {
        let Some(length) = row.length.as_deref().and_then(fastener_length) else {
            continue;
        };
        if !own.same_thread(thread) {
            continue;
        }
        if length < needed - 1e-6 {
            short = true;
        } else if best.as_ref().is_none_or(|(least, _)| length < least - 1e-6) {
            best = Some((length, part));
        }
    }
    best.map(|(_, part)| part).ok_or(short)
}

fn nut_for(libraries: &[InstalledLibrary], thread: &BoltThread) -> Option<LibraryPart> {
    fasteners(libraries, FastenerKind::Nut)
        .find(|(own, ..)| own.same_thread(thread))
        .map(|(_, _, part)| part)
}

fn washer_for(libraries: &[InstalledLibrary], thread: &BoltThread) -> Option<LibraryPart> {
    fasteners(libraries, FastenerKind::Washer)
        .find(|(own, ..)| own.same_size(thread))
        .map(|(_, _, part)| part)
}

/// The thread of a flange's bolts: of those a bolt of its size has, the
/// first that the libraries have both screws and nuts of, else the first.
fn thread_for(libraries: &[InstalledLibrary], size: &str) -> Option<BoltThread> {
    let choices = BoltThread::of(size)?.choices();
    let whole = choices.iter().find(|thread| {
        nut_for(libraries, thread).is_some()
            && fasteners(libraries, FastenerKind::Screw).any(|(own, ..)| own.same_thread(thread))
    });
    whole.or(choices.first()).copied()
}

/// The place of a flange's `k`th bolt hole on its back, or `lift` off it (a
/// washer's thickness), in the frame of its end: z out of the back.
fn hole_back(bolts: &PortBolts, k: u32, lift: f64) -> Option<RelativeFrame> {
    let count = bolts.count_number()?;
    let radius = bolts.circle_mm()? / 2.0;
    let angle = (f64::from(k) + 0.5) * std::f64::consts::TAU / f64::from(count);
    Some(RelativeFrame {
        origin: Some([
            radius * angle.cos(),
            radius * angle.sin(),
            -bolts.thickness_mm()? - lift,
        ]),
        z_axis: Some([0.0, 0.0, -1.0]),
        x_axis: Some([1.0, 0.0, 0.0]),
        nearest: false,
    })
}

/// How far apart the two ends of one axis are, along the first one's z.
fn apart(a: &PlacedEnd, b: &PlacedEnd) -> Option<f64> {
    let [from, _, _, z] = frame_parts(&a.at);
    let way = sub(frame_parts(&b.at)[0], from);
    let along = dot(way, z);
    let aside = sub(way, z.map(|v| v * along));
    (dot(aside, aside).sqrt() <= ON_AXIS).then_some(along)
}

/// The two ends by which two components are joined: of those on one axis
/// that face each other the nearest, `a`'s first.
fn facing(
    ends: &[PlacedEnd],
    a: OccurrenceUid,
    b: OccurrenceUid,
) -> Option<(&PlacedEnd, &PlacedEnd)> {
    let of = |occurrence: OccurrenceUid| {
        ends.iter()
            .filter(move |end| end.path.first() == Some(&occurrence))
    };
    let mut best: Option<(f64, (&PlacedEnd, &PlacedEnd))> = None;
    for own in of(a) {
        for other in of(b) {
            if dot(frame_parts(&own.at)[3], frame_parts(&other.at)[3]) > -OPPOSED {
                continue;
            }
            let Some(off) = apart(own, other).map(f64::abs) else {
                continue;
            };
            if best.as_ref().is_none_or(|(least, _)| off < *least) {
                best = Some((off, (own, other)));
            }
        }
    }
    best.map(|(_, ends)| ends)
}

/// What the weld seam between two ends is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SeamBetween {
    /// A groove weld across a butt weld's root gap, or a fillet weld round
    /// a socket's rim.
    kind: WeldType,
    /// The weld's first part is the other end's: a fillet's is the socket,
    /// whose rim lies on the pipe.
    other_first: bool,
    /// The thinner wall, when the library gives one.
    wall: Option<f64>,
    /// How far apart the ends are.
    gap: f64,
}

impl SeamBetween {
    /// None for ends that are joined otherwise than by a weld.
    fn of(own: &PlacedEnd, other: &PlacedEnd) -> Option<Self> {
        let (a, b) = (own.end()?, other.end()?);
        let inside = |end: &PipeEnd| end.side() == Some(MountThreadSide::Inside);
        let socket = [&a, &b]
            .into_iter()
            .any(|end| end.joint() == PortJoint::SocketWeld && inside(end));
        let kind = match depth(&a, &b).kind {
            DepthKind::RootGap => WeldType::Groove,
            DepthKind::InsertionDepth if socket => WeldType::Fillet,
            _ => return None,
        };
        Some(Self {
            kind,
            other_first: kind == WeldType::Fillet && inside(&b),
            wall: [&a, &b]
                .into_iter()
                .filter_map(|end| end.port.wall_mm())
                .reduce(f64::min),
            gap: apart(own, other).unwrap_or(0.0).abs(),
        })
    }

    /// The two ends, the weld's first part first.
    fn order<'e>(
        &self,
        own: &'e PlacedEnd,
        other: &'e PlacedEnd,
    ) -> (&'e PlacedEnd, &'e PlacedEnd) {
        if self.other_first {
            (other, own)
        } else {
            (own, other)
        }
    }

    /// The weld's own root gap. A fillet's is a socket's play round the
    /// pipe: no wider than the weld (mitcad#7429). A groove has none, so
    /// that it is as wide as the gap between the ends, but for one wider
    /// than a weld looks across.
    fn root_gap(&self, wall: f64) -> Option<ValueInput> {
        match self.kind {
            WeldType::Fillet => Some(ValueInput::Number(wall)),
            _ => (self.gap > widest_gap(wall)).then_some(ValueInput::Number(self.gap)),
        }
    }
}

/// A weld seam of a placed component as it is before the component's edit.
#[derive(Debug, Clone)]
pub(crate) struct PlacedSeam {
    weld: FeatureUid,
    name: String,
    /// The component is the weld's first part.
    first: bool,
    /// The occurrence at the seam's other side.
    beside: OccurrenceUid,
    /// The weld is as thick as the wall.
    of_wall: bool,
    /// Its root gap is a number, as wide as the ends are apart, a fillet's
    /// as the wall.
    of_gap: bool,
}

pub(crate) trait PipingSetOps<K: Kernel> {
    fn is_gasket(&self, end: &PlacedEnd) -> bool;
    fn placed_end(&self, path: &[OccurrenceUid], name: &str) -> Option<PlacedEnd>;
    fn next_end(&self, path: &[OccurrenceUid], from: Option<&str>) -> Option<NextEnd>;
    fn place_gasket(
        &mut self,
        flange: &PlacedEnd,
        thickness: Option<&ValueInput>,
        set: &mut FlangeSet,
    ) -> Result<Option<PlacedEnd>, ModelError>;
    fn match_flange(
        &mut self,
        path: &[OccurrenceUid],
        part: &LibraryPart,
        parameters: &BTreeMap<String, ValueInput>,
        set: &mut FlangeSet,
    ) -> Result<(), ModelError>;
    fn bolt_flanges(
        &mut self,
        there: &PlacedEnd,
        path: &[OccurrenceUid],
        name: &str,
        set: &mut FlangeSet,
    ) -> Result<(), ModelError>;
    fn place_bolts(
        &mut self,
        a: &PlacedEnd,
        b: &PlacedEnd,
        set: &mut FlangeSet,
    ) -> Result<(), ModelError>;
    fn fill_holes(
        &mut self,
        part: &LibraryPart,
        role: &'static str,
        at: (&PlacedEnd, f64),
        bolts: &PortBolts,
        set: &mut FlangeSet,
    ) -> Result<f64, ModelError>;
    fn weld_ends(
        &mut self,
        path: &[OccurrenceUid],
        name: &str,
        other: &PlacedEnd,
        left_out: &mut Vec<String>,
    ) -> Result<Option<FeatureUid>, ModelError>;
    fn seam_def(
        &self,
        seam: &SeamBetween,
        wall: f64,
        first: &PlacedEnd,
        second: &PlacedEnd,
    ) -> Result<Option<WeldDef<ValueInput>>, ModelError>;
    fn seams_of(&self, occurrence: OccurrenceUid) -> Vec<PlacedSeam>;
    fn follow_seams(
        &mut self,
        occurrence: OccurrenceUid,
        seams: &[PlacedSeam],
    ) -> Result<Vec<String>, ModelError>;
    fn follow_seam(
        &mut self,
        seam: &PlacedSeam,
        now: &SeamBetween,
        own: &PlacedEnd,
        other: &PlacedEnd,
    ) -> Result<(), ModelError>;
}

impl<K: Kernel> PipingSetOps<K> for Document<K> {
    fn is_gasket(&self, end: &PlacedEnd) -> bool {
        self.end_piping(end)
            .is_some_and(|placed| placed.shape == PipeShape::Gasket)
    }

    fn placed_end(&self, path: &[OccurrenceUid], name: &str) -> Option<PlacedEnd> {
        self.placed_ends()
            .into_iter()
            .find(|end| end.path.starts_with(path) && end.spec.name == name)
    }

    /// The free end of a placed component that a line goes on from: the one
    /// straight across from the end `from` (a tee's run), else its first.
    fn next_end(&self, path: &[OccurrenceUid], from: Option<&str>) -> Option<NextEnd> {
        let ends: Vec<PlacedEnd> = self
            .placed_ends()
            .into_iter()
            .filter(|end| end.path.starts_with(path))
            .collect();
        let out = |end: &PlacedEnd| frame_parts(&end.at)[3];
        // (Without a joint the line starts at the component's first end and
        // goes on from the one across.)
        let start = match from {
            Some(name) => ends.iter().find(|end| end.spec.name == name),
            None => ends.first(),
        };
        let across = |end: &PlacedEnd| start.map_or(0.0, |start| dot(out(start), out(end)));
        let mut free: Vec<&PlacedEnd> = ends.iter().filter(|end| end.free).collect();
        if free.len() > 1
            && let Some(start) = start
        {
            free.retain(|end| end.feature != start.feature);
        }
        // (The first of those equally across: the order of the design's
        // ends.)
        free.into_iter()
            .reduce(|best, end| {
                if across(end) < across(best) - 1e-9 {
                    end
                } else {
                    best
                }
            })
            .map(|end| (end.path.clone(), end.spec.name.clone()))
    }

    /// Puts a gasket on a flange's face and gives its other end, for the
    /// second flange; None, and told, when no library has one.
    fn place_gasket(
        &mut self,
        flange: &PlacedEnd,
        thickness: Option<&ValueInput>,
        set: &mut FlangeSet,
    ) -> Result<Option<PlacedEnd>, ModelError> {
        let gap = |end: &PlacedEnd| end.spec.port.as_ref().and_then(|p| p.gap_mm());
        // A gasket is there already.
        if self.is_gasket(flange) {
            set.thickness = gap(flange).unwrap_or(0.0);
            return Ok(Some(flange.clone()));
        }
        let asked = thickness
            .map(|value| value_in(self, value, Unit::MM))
            .transpose()?;
        let wanted = asked.or(gap(flange)).unwrap_or(0.0);
        set.thickness = wanted;
        let Some(face) = flange.end() else {
            return Ok(None);
        };
        let lists = match self.link_resolver() {
            Some(resolver) => resolver.piping_parts().map_err(refuse)?,
            None => Vec::new(),
        };
        // The gaskets that fit, the thickness asked for before another.
        let mut best: Option<GasketFound> = None;
        for part in lists.iter().flat_map(|list| list.iter()) {
            for size in part.sizes.iter().filter(|s| s.shape == PipeShape::Gasket) {
                let own = size.ends.iter().find(|end| {
                    end.end().is_some_and(|own| {
                        own.joint() == PortJoint::Flange && fit(&own, &face).is_ok()
                    })
                });
                let Some(own) = own else {
                    continue;
                };
                let thick = own.0.port.as_ref().and_then(|p| p.gap_mm()).unwrap_or(0.0);
                let off = (thick - wanted).abs();
                if asked.is_some() && off > 1e-6 {
                    continue;
                }
                if best
                    .as_ref()
                    .is_some_and(|(least, ..)| off >= *least - 1e-9)
                {
                    continue;
                }
                let values = size
                    .values
                    .iter()
                    .map(|(name, value)| (name.clone(), ValueInput::Name(value.clone())))
                    .collect();
                let from = LibraryPart {
                    library: part.library.clone(),
                    url: part.url.clone(),
                    rev: part.rev.clone(),
                    component: part.component.clone(),
                    config: size.config.clone(),
                    standard: String::new(),
                    part: None,
                };
                best = Some((off, thick, from, values, own.name().to_owned()));
            }
        }
        let Some((_, thick, part, values, name)) = best else {
            set.left_out.push(
                "No library on this computer has a gasket for this flange, so it is left out."
                    .to_owned(),
            );
            return Ok(None);
        };
        let made = self.insert_library(
            &part,
            &InsertOptions {
                link: true,
                mount: Some(MountInput {
                    frame: Some(name.clone()),
                    at: at_end(&flange.path, flange.feature),
                    rotate: None,
                    offset: None,
                    gap: None,
                    flip: false,
                    size: None,
                    frame_choice: None,
                    size_kept: Vec::new(),
                }),
                parameters: Some(values),
                ..InsertOptions::default()
            },
        )?;
        set.thickness = thick;
        set.items.push(SetItem {
            role: "gasket",
            component: made.component,
            occurrence: made.occurrence,
        });
        Ok(self
            .placed_ends()
            .into_iter()
            .find(|end| end.path.starts_with(&[made.occurrence]) && end.spec.name != name))
    }

    /// Places the matching flange of the one at `path`, with the gasket and
    /// the bolts.
    fn match_flange(
        &mut self,
        path: &[OccurrenceUid],
        part: &LibraryPart,
        parameters: &BTreeMap<String, ValueInput>,
        set: &mut FlangeSet,
    ) -> Result<(), ModelError> {
        let face = self.placed_ends().into_iter().find(|end| {
            end.free
                && end.path.starts_with(path)
                && end
                    .end()
                    .is_some_and(|own| own.joint() == PortJoint::Flange)
        });
        let Some(face) = face else {
            set.left_out.push(
                "This flange has no free face for another flange, so the matching flange, the \
                 gasket and the bolts are left out."
                    .to_owned(),
            );
            return Ok(());
        };
        let gasket = self.place_gasket(&face, None, set)?;
        let offset = match &gasket {
            Some(_) => None,
            None => Some(ValueInput::Number(DepthKind::Gasket.offset(set.thickness))),
        };
        let on = gasket.as_ref().unwrap_or(&face);
        let name = face.spec.name.clone();
        let made = self.insert_library(
            part,
            &InsertOptions {
                link: true,
                mount: Some(MountInput {
                    frame: Some(name.clone()),
                    at: at_end(&on.path, on.feature),
                    rotate: None,
                    offset,
                    gap: None,
                    flip: false,
                    size: None,
                    frame_choice: None,
                    size_kept: Vec::new(),
                }),
                parameters: Some(parameters.clone()),
                ..InsertOptions::default()
            },
        )?;
        set.items.push(SetItem {
            role: "flange",
            component: made.component,
            occurrence: made.occurrence,
        });
        set.last = Some(vec![made.occurrence]);
        match self.placed_end(&[made.occurrence], &name) {
            Some(other) => self.place_bolts(&face, &other, set),
            None => Ok(()),
        }
    }

    /// The bolts between the flange at `path` and the one it was put on:
    /// `there` its end, or the end of the gasket on it.
    fn bolt_flanges(
        &mut self,
        there: &PlacedEnd,
        path: &[OccurrenceUid],
        name: &str,
        set: &mut FlangeSet,
    ) -> Result<(), ModelError> {
        let Some(own) = self.placed_end(path, name) else {
            return Ok(());
        };
        let first = if self.is_gasket(there) {
            // The flange on the gasket's other side.
            let mut near: Vec<(f64, PlacedEnd)> = self
                .placed_ends()
                .into_iter()
                .filter(|end| end.path != own.path && end.path != there.path)
                .filter(|end| end.end().is_some_and(|e| e.joint() == PortJoint::Flange))
                .filter_map(|end| Some((apart(there, &end)?.abs(), end)))
                .filter(|(off, _)| *off <= GASKET_REACH)
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            near.into_iter().map(|(_, end)| end).next()
        } else {
            Some(there.clone())
        };
        match first {
            Some(first) => self.place_bolts(&first, &own, set),
            None => {
                set.left_out.push(
                    "There is no flange on the other side of this gasket, so the bolts are left \
                     out."
                        .to_owned(),
                );
                Ok(())
            }
        }
    }

    fn place_bolts(
        &mut self,
        a: &PlacedEnd,
        b: &PlacedEnd,
        set: &mut FlangeSet,
    ) -> Result<(), ModelError> {
        let bolts = |end: &PlacedEnd| end.spec.port.as_ref().and_then(|p| p.bolts.clone());
        let known = bolts(a).zip(bolts(b)).and_then(|(first, second)| {
            let grip = first.thickness_mm()? + second.thickness_mm()?;
            let size = first.size.name()?.to_owned();
            Some((first, second, grip, size))
        });
        let Some((first, second, plates, size)) = known else {
            set.left_out.push(
                "The library does not say how these flanges are bolted, so the bolts are left out."
                    .to_owned(),
            );
            return Ok(());
        };
        let libraries = match self.link_resolver() {
            Some(resolver) => resolver.installed_libraries().map_err(refuse)?,
            None => Vec::new(),
        };
        let no_bolts =
            "No library on this computer has bolts of this flange's size, so they are left out.";
        let no_nuts =
            "No library on this computer has nuts of this flange's size, so they are left out.";
        let known =
            thread_for(&libraries, &size).and_then(|thread| Some((thread, thread.nut_height()?)));
        let Some((thread, nut_height)) = known else {
            set.left_out.extend([no_bolts, no_nuts].map(str::to_owned));
            return Ok(());
        };
        let nut = nut_for(&libraries, &thread);
        // A washer under each nut, where a library has one.
        let washer = nut.as_ref().and_then(|_| washer_for(&libraries, &thread));
        let lift = match washer {
            Some(washer) => self.fill_holes(&washer, "washer", (b, 0.0), &second, set)?,
            None => 0.0,
        };
        let needed = plates + set.thickness + lift + nut_height;
        match screw_for(&libraries, &thread, needed) {
            Ok(screw) => {
                self.fill_holes(&screw, "bolt", (a, 0.0), &first, set)?;
            }
            Err(true) => set.left_out.push(
                "No library on this computer has bolts long enough for these flanges, so they are \
                 left out."
                    .to_owned(),
            ),
            Err(false) => set.left_out.push(no_bolts.to_owned()),
        }
        match nut {
            Some(nut) => {
                self.fill_holes(&nut, "nut", (b, lift), &second, set)?;
            }
            None => set.left_out.push(no_nuts.to_owned()),
        }
        Ok(())
    }

    /// Puts a screw, a washer or a nut on the back of a flange, `lift` off
    /// it, in each of its holes; gives how thick it is there, mm.
    fn fill_holes(
        &mut self,
        part: &LibraryPart,
        role: &'static str,
        (end, lift): (&PlacedEnd, f64),
        bolts: &PortBolts,
        set: &mut FlangeSet,
    ) -> Result<f64, ModelError> {
        let holes: Vec<RelativeFrame> = (0..bolts.count_number().unwrap_or(0))
            .filter_map(|k| hole_back(bolts, k, lift))
            .collect();
        if holes.is_empty() {
            return Ok(0.0);
        }
        let made: Inserted = self.insert_library(
            part,
            &InsertOptions {
                link: true,
                parameters: Some(BTreeMap::new()),
                ..InsertOptions::default()
            },
        )?;
        let own = made
            .frames
            .iter()
            .find(|f| f.spec.name == "seat")
            .or(made.frames.first())
            .and_then(|own| {
                let frames = self.frames_under(made.component);
                frames.into_iter().find(|f| f.frame.feature == own.feature)
            })
            .ok_or_else(|| refuse("The library's bolts and nuts have no mount frame."))?;
        let thick = self.part_bounds(made.component).map_or(0.0, |bounds| {
            let [seat, _, _, out] = frame_parts(&own.at);
            let behind = bounds.corners().map(|corner| -dot(sub(corner, seat), out));
            behind.fold(0.0, f64::max)
        });
        let host = self.assembly().active;
        let end = end.clone();
        let placed = self.apply(|state| {
            let mut placed = Vec::with_capacity(holes.len());
            for (k, hole) in holes.iter().enumerate() {
                let [origin, x, z] =
                    [hole.origin, hole.x_axis, hole.z_axis].map(|v| v.unwrap_or_default());
                let transform = end
                    .at
                    .after(&frame(origin, x, z))
                    .after(&alignment(0.0, 0.0, true))
                    .after(&inverse(&own.at));
                let occurrence = if k == 0 {
                    if let Some(o) = state.assembly.occurrence_mut(made.occurrence) {
                        o.transform = transform;
                    }
                    made.occurrence
                } else {
                    state.assembly.place(made.component, host, transform)
                };
                let mut path = vec![occurrence];
                path.extend(own.frame.path.iter().copied());
                let joint = JointDef::<ValueInput> {
                    kind: JointKind::Rigid,
                    slide_axis: SlideAxis::Z,
                    a: JointOrigin {
                        occurrence: OccurrencePath(path),
                        geometry: GeomRef::Datum(own.frame.feature),
                        direction: None,
                        frame_override: None,
                    },
                    b: JointOrigin {
                        occurrence: OccurrencePath(end.path.clone()),
                        geometry: GeomRef::Datum(end.feature),
                        direction: None,
                        frame_override: Some(FrameOverride {
                            relative: Some(*hole),
                            ..FrameOverride::default()
                        }),
                    },
                    x_offset: None,
                    y_offset: None,
                    offset: None,
                    angle: None,
                    flip: true,
                    limits: BTreeMap::new(),
                    position: BTreeMap::new(),
                    start: BTreeMap::new(),
                    offset_from: Default::default(),
                    gap: None,
                };
                add_feature(state, FeatureDef::Joint(joint), host)?;
                placed.push(occurrence);
            }
            Ok(("Place Bolts".to_owned(), placed))
        })?;
        set.items
            .extend(placed.into_iter().map(|occurrence| SetItem {
                role,
                component: made.component,
                occurrence,
            }));
        Ok(thick)
    }

    /// The seam between two ends that are welded: a groove weld across a
    /// butt weld's root gap, a fillet weld round a socket's rim, each as
    /// thick as the wall. The two components may be copies of one
    /// (mitcad#7511). None for ends that are joined otherwise, and for a
    /// seam that cannot be made, which is told.
    fn weld_ends(
        &mut self,
        path: &[OccurrenceUid],
        name: &str,
        other: &PlacedEnd,
        left_out: &mut Vec<String>,
    ) -> Result<Option<FeatureUid>, ModelError> {
        let Some(own) = self.placed_end(path, name) else {
            return Ok(None);
        };
        let Some(seam) = SeamBetween::of(&own, other) else {
            return Ok(None);
        };
        let Some(wall) = seam.wall else {
            left_out.push(
                "The library does not give the walls of the welded ends, so the weld seam is left \
                 out."
                    .to_owned(),
            );
            return Ok(None);
        };
        if seam.kind == WeldType::Groove && seam.gap <= NO_GAP {
            left_out.push(
                "The welded ends have no root gap for a weld seam to fill, so it is left out."
                    .to_owned(),
            );
            return Ok(None);
        }
        let (first, second) = seam.order(&own, other);
        let def = self
            .seam_def(&seam, wall, first, second)?
            .ok_or_else(|| refuse("A component without a body has no weld seam."))?;
        let uid = self.add_feature(&FeatureDef::Weld(def), None)?.uid;
        if let Some(FeatureStatus::Failed(why)) = self.status(uid) {
            left_out.push(format!(
                "The weld seam cannot be made and is left out: {}",
                why.message
            ));
            self.delete_feature(uid, false)?;
            return Ok(None);
        }
        Ok(Some(uid))
    }

    /// The weld of a seam `wall` thick between two ends; None where a
    /// component has no body. Each part is named with the place it is seen
    /// at, the second by a link of its own: two copies of one component are
    /// one body (mitcad#7511).
    fn seam_def(
        &self,
        seam: &SeamBetween,
        wall: f64,
        first: &PlacedEnd,
        second: &PlacedEnd,
    ) -> Result<Option<WeldDef<ValueInput>>, ModelError> {
        let body_of = |end: &PlacedEnd| self.component_bodies(end.component).first().copied();
        let (Some(body), Some(other)) = (body_of(first), body_of(second)) else {
            return Ok(None);
        };
        let assembly = self.assembly();
        let host = first_path(assembly, assembly.active, None).map_err(refuse)?;
        let link = |end: &PlacedEnd| OccurrenceLink {
            source: OccurrencePath(host.iter().chain(&end.path).copied().collect()),
            target: OccurrencePath(host.clone()),
            position: None,
        };
        let groove = seam.kind == WeldType::Groove;
        Ok(Some(WeldDef {
            kind: seam.kind,
            body,
            other,
            edges: Vec::new(),
            links: BTreeMap::from([(body, link(first))]),
            other_link: Some(link(second)),
            size: ValueInput::Number(wall),
            leg2: None,
            penetration: None,
            // A square groove: the seam fills the root gap as it is, also
            // after an edit, and takes nothing from the two components.
            angle: groove.then_some(ValueInput::Number(0.0)),
            bevel1: None,
            bevel2: None,
            root_gap: seam.root_gap(wall),
            root_gap1: None,
            root_gap2: None,
            length: None,
            pitch: None,
            side: WeldSides::Arrow,
            process: None,
            bead: WeldBead::Solid,
        }))
    }

    /// The weld seams between a placed component and those beside it, for
    /// [`PipingSetOps::follow_seams`] after its edit (mitcad#7511).
    fn seams_of(&self, occurrence: OccurrenceUid) -> Vec<PlacedSeam> {
        let host = self.assembly().active;
        let ends = self.placed_ends();
        let params = self.parameters();
        // The active component's occurrence a part is in.
        let place = |link: Option<&OccurrenceLink>| {
            let link = link.filter(|link| link.position.is_none())?;
            let below = link.source.0.strip_prefix(link.target.0.as_slice())?;
            below.first().copied()
        };
        let mut out = Vec::new();
        for entry in self.features() {
            let FeatureDef::Weld(def) = &entry.def else {
                continue;
            };
            if entry.component != host || entry.suppressed {
                continue;
            }
            let (Some(a), Some(b)) = (place(def.first_link()), place(def.second_link())) else {
                continue;
            };
            let first = a == occurrence;
            if a == b || !(first || b == occurrence) {
                continue;
            }
            let beside = if first { b } else { a };
            let between = facing(&ends, occurrence, beside)
                .and_then(|(own, other)| SeamBetween::of(own, other))
                .filter(|seam| seam.kind == def.kind);
            // (Another weld than one of the two ends.)
            let Some(between) = between else {
                continue;
            };
            let is = |id: Option<ParamId>, wanted: Option<f64>| {
                id.and_then(|id| params.value(id))
                    .zip(wanted)
                    .is_some_and(|(value, wanted)| (value - wanted).abs() < 1e-6)
            };
            // (A fillet's root gap is as wide as the wall, mitcad#7429.)
            let gap = match between.kind {
                WeldType::Fillet => between.wall,
                _ => Some(between.gap),
            };
            out.push(PlacedSeam {
                weld: entry.uid,
                name: entry.name.clone(),
                first,
                beside,
                of_wall: is(Some(def.size), between.wall),
                of_gap: is(def.root_gap, gap),
            });
        }
        out
    }

    /// Puts the seams of an edited component on its ends as they are now
    /// (mitcad#7511): its body, the wall's thickness and, where the seam has
    /// one, the root gap. What a person changed in the weld stays. Those
    /// that cannot be made stay in the design and are told, by their names.
    fn follow_seams(
        &mut self,
        occurrence: OccurrenceUid,
        seams: &[PlacedSeam],
    ) -> Result<Vec<String>, ModelError> {
        let mut told = Vec::new();
        for seam in seams {
            let ends = self.placed_ends();
            let mut no_gap = false;
            if let Some((own, other)) = facing(&ends, occurrence, seam.beside)
                && let Some(now) = SeamBetween::of(own, other)
            {
                no_gap = now.kind == WeldType::Groove && now.gap <= NO_GAP;
                self.follow_seam(seam, &now, own, other)?;
            }
            let Some(FeatureStatus::Failed(why)) = self.status(seam.weld) else {
                continue;
            };
            let name = &seam.name;
            told.push(if no_gap {
                format!(
                    "The weld seam {name} cannot be made: the welded ends have no root gap for it \
                     to fill."
                )
            } else {
                format!("The weld seam {name} cannot be made: {}", why.message)
            });
        }
        Ok(told)
    }

    fn follow_seam(
        &mut self,
        seam: &PlacedSeam,
        now: &SeamBetween,
        own: &PlacedEnd,
        other: &PlacedEnd,
    ) -> Result<(), ModelError> {
        let params = self.parameters();
        let Some(entry) = self.feature(seam.weld) else {
            return Ok(());
        };
        let (FeatureDef::Weld(stored), FeatureDef::Weld(was)) =
            (&entry.def, as_input(&entry.def, params))
        else {
            return Ok(());
        };
        let size = params.value(stored.size).unwrap_or(0.0);
        let wall = now.wall.filter(|_| seam.of_wall).unwrap_or(size);
        // A pipe in a socket is welded from the socket; else the parts keep
        // their order.
        let order = now.order(own, other);
        let kept = if seam.first {
            (own, other)
        } else {
            (other, own)
        };
        let same =
            now.kind == was.kind && (now.kind != WeldType::Fillet || std::ptr::eq(order.0, kept.0));
        let (first, second) = if same { kept } else { order };
        let Some(new) = self.seam_def(now, wall, first, second)? else {
            return Ok(());
        };
        let def = if same {
            // (A fillet without a root gap keeps none.)
            let fillet = now.kind == WeldType::Fillet;
            let fixed = !seam.of_gap && (fillet || was.root_gap.is_some());
            let fixed = fixed || was.root_gap1.is_some() || was.root_gap2.is_some();
            // (Another body of the component than its first one stays.)
            let still = |end: &PlacedEnd, was: BodyUid, new: BodyUid| {
                if self.component_bodies(end.component).contains(&was) {
                    was
                } else {
                    new
                }
            };
            let body = still(first, was.body, new.body);
            WeldDef {
                body,
                other: still(second, was.other, new.other),
                links: new.links.into_values().map(|link| (body, link)).collect(),
                other_link: new.other_link,
                size: if (wall - size).abs() > 1e-9 {
                    new.size
                } else {
                    was.size.clone()
                },
                root_gap: if fixed {
                    was.root_gap.clone()
                } else if fillet {
                    now.wall.map(ValueInput::Number)
                } else {
                    new.root_gap
                },
                ..was.clone()
            }
        } else {
            WeldDef {
                process: was.process.clone(),
                bead: was.bead,
                ..new
            }
        };
        if def != was {
            self.edit_feature(seam.weld, &FeatureDef::Weld(def))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model::fasteners::Fastener;

    /// The threads and lengths of a component's rows.
    type Rows<'a> = &'a [(&'a str, &'a str)];

    /// A library of components, each a kind and its rows.
    fn library(components: &[(FastenerKind, Rows)]) -> InstalledLibrary {
        let component = |(at, (kind, rows)): (usize, &(FastenerKind, Rows))| {
            let rows = rows.iter().map(|(thread, length)| FastenerRow {
                row: format!("{thread} {length}").trim().to_owned(),
                thread: (*thread).to_owned(),
                length: (!length.is_empty()).then(|| (*length).to_owned()),
            });
            mitcad_model::library::InstalledComponent {
                id: format!("part-{at}"),
                fastener: Some(Fastener {
                    kind: *kind,
                    rows: rows.collect(),
                }),
                ..Default::default()
            }
        };
        InstalledLibrary {
            id: "bolts".into(),
            components: components.iter().enumerate().map(component).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn the_shortest_screw_that_is_long_enough_is_taken() {
        let libraries = [library(&[
            (
                FastenerKind::Screw,
                &[
                    ("M16", "50"),
                    ("M16", "70"),
                    ("M16", "60"),
                    ("M16x1.5", "55"),
                    ("M12", "60"),
                    ("1 1/8-7 UNC", "6 in"),
                    ("1 1/8-8 UN", "5 in"),
                ],
            ),
            (
                FastenerKind::Nut,
                &[("M12", ""), ("M16", ""), ("1 1/8-8 UN", "")],
            ),
        ])];
        let thread = thread_for(&libraries, "M16").unwrap();
        let config = |found: Result<LibraryPart, bool>| found.map(|p| p.config.unwrap());
        assert_eq!(
            config(screw_for(&libraries, &thread, 54.8)),
            Ok("M16 60".into())
        );
        assert_eq!(config(screw_for(&libraries, &thread, 71.0)), Err(true));
        let large = thread_for(&libraries, "M20").unwrap();
        assert_eq!(config(screw_for(&libraries, &large, 10.0)), Err(false));
        // An inch size without its threads per inch: the thread the
        // libraries have a screw and a nut of.
        let inch = thread_for(&libraries, "1 1/8").unwrap();
        assert_eq!(
            config(screw_for(&libraries, &inch, 100.0)),
            Ok("1 1/8-8 UN 5 in".into())
        );
    }

    #[test]
    fn a_flanges_holes_lie_beside_its_x_axis() {
        let bolts: PortBolts = serde_json::from_value(serde_json::json!(
            {"count": 4, "circle": 100, "size": "M16", "thickness": 18}
        ))
        .unwrap();
        let first = hole_back(&bolts, 0, 0.0).unwrap().origin.unwrap();
        let half = 50.0 * std::f64::consts::FRAC_1_SQRT_2;
        assert!((first[0] - half).abs() < 1e-9 && (first[1] - half).abs() < 1e-9);
        assert_eq!(first[2], -18.0);
        assert!(hole_back(&bolts, 3, 2.0).unwrap().origin.unwrap()[2] == -20.0);
    }
}
