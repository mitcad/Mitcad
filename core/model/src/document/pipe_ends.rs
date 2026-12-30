// SPDX-License-Identifier: MIT
//! The pipe ends of a design (mitcad#7161; `reference/build.md`, "Piping"):
//! every mount frame with a `port` or a pipe thread in the active component
//! and in what is placed in it, once for each place, and whether something is
//! joined to it;
//! what a click is for a piping component ([`EndPick`]); and what a placed
//! piping component is ([`PlacedPiping`]).
//!
//! An end is joined when a joint is on its frame or on another joint origin
//! of the same end (a socket's rim and its stop, where the pipe ends:
//! mitcad#7429), when a pipe's length runs to it (a bound length's target),
//! or when it is the far end of such a pipe.

use std::collections::{BTreeMap, BTreeSet};

use super::hole_way::{Goes, HoleIs};
use super::mounts::{MountAt, MountInput};
use super::{Document, ModelError};
use crate::datum::Datum;
use crate::features::geom_ref::GeomRef;
use crate::features::joint::{MountSpec, evaluated_mount_of};
use crate::features::{FeatureDef, MountThreadSide, NominalThread};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::{frame, frame_parts};
use crate::kernel::Kernel;
use crate::library::LibraryRef;
use crate::parameters::ParamId;
use crate::pipe_fit::PipeEnd;
use crate::piping_parts::{PipeShape, PipingBlock};
use crate::transform::Transform;
use mitcad_vec3::{distance, dot, norm, sub};

/// A pipe end of the design in one of its places.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedEnd {
    /// The occurrences from the active component to the one the frame is
    /// in; empty for the active component's own.
    pub path: Vec<OccurrenceUid>,
    pub component: ComponentUid,
    /// Its joint origin.
    pub feature: FeatureUid,
    pub spec: MountSpec,
    /// Its frame in its own component and in the active one.
    pub local: Transform,
    pub at: Transform,
    /// Nothing is joined to it.
    pub free: bool,
}

impl PlacedEnd {
    pub fn end(&self) -> Option<PipeEnd> {
        PipeEnd::of(&self.spec)
    }
}

/// What a click is for a piping component.
#[derive(Debug, Clone, PartialEq)]
pub enum EndPick {
    /// An end of a placed piping component.
    End(Box<PlacedEnd>),
    /// A hole (`side` inside) or a round end of an ordinary body, with its
    /// thread when it has one.
    Round {
        side: MountThreadSide,
        diameter: Option<f64>,
        thread: Option<NominalThread>,
    },
    /// A flat face or a plane.
    Flat,
}

/// What a placed piping component is.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedPiping {
    /// Its library, component and version.
    pub library: LibraryRef,
    pub config: Option<String>,
    pub shape: PipeShape,
    pub material: String,
    /// Its options' values as texts, a pipe's length left out.
    pub options: BTreeMap<String, String>,
    /// A pipe's length: the option that sets it and its value, mm.
    pub length: Option<(String, f64)>,
}

impl PlacedPiping {
    /// A pipe's name in the lists: `name`, the library's designation or the
    /// component's name, with the size and the material it does not say, and
    /// with `cut` its length.
    pub fn designation(&self, name: &str, cut: bool) -> String {
        let mut out = name.trim().to_owned();
        let known = out.to_lowercase();
        for text in self.options.values().chain([&self.material]) {
            let text = text.trim();
            if !text.is_empty() && !known.contains(&text.to_lowercase()) {
                out.push_str(", ");
                out.push_str(text);
            }
        }
        if let Some((_, length)) = self.length.as_ref().filter(|_| cut) {
            out.push_str(&format!(", {} mm", (length * 100.0).round() / 100.0));
        }
        out
    }
}

/// How far off an end's axis another joint origin of it may be, mm.
const ON_AXIS: f64 = 0.01;

/// Whether a joint origin with the frame `other` is another one of the end
/// `end`, both in the end's component: on its axis pointing the same way, no
/// farther behind its rim than a pipe goes in, or at the same point where it
/// is no pipe end itself (`is_end`).
fn same_end(end: &PlacedEnd, other: &Transform, is_end: bool) -> bool {
    let [rim, _, _, out] = frame_parts(&end.local);
    let [place, _, _, way] = frame_parts(other);
    if !is_end && distance(rim, place) <= ON_AXIS {
        return true;
    }
    let depth = end.spec.port.as_ref().and_then(|port| port.depth_mm());
    let off = sub(rim, place);
    let behind = dot(off, out);
    let aside = sub(off, out.map(|v| v * behind));
    dot(out, way) > 1.0 - 1e-9
        && norm(aside) <= ON_AXIS
        && (-ON_AXIS..=depth.unwrap_or(0.0) + ON_AXIS).contains(&behind)
}

/// A place of a frame in the whole design: the occurrences from its root and
/// the joint origin.
type EndPlace = (Vec<OccurrenceUid>, FeatureUid);

impl<K: Kernel> Document<K> {
    /// The occurrences from the root to every place a geometry reference of
    /// a feature of `owner` names through `path`.
    fn end_places(
        &self,
        owner: ComponentUid,
        path: &[OccurrenceUid],
        geometry: &GeomRef,
    ) -> Vec<EndPlace> {
        let feature = match geometry {
            GeomRef::Datum(uid) => *uid,
            // The frame of a derived part that a joint origin is on.
            GeomRef::Mount { .. } => {
                let found = self.marker_features().iter().find(|entry| {
                    matches!(&entry.def, FeatureDef::JointOrigin(def)
                        if def.mount.is_some() && def.geometry == *geometry)
                });
                match found {
                    Some(entry) => entry.uid,
                    None => return Vec::new(),
                }
            }
            _ => return Vec::new(),
        };
        self.state
            .assembly
            .paths_to(owner)
            .into_iter()
            .map(|mut whole| {
                whole.extend(path.iter().copied());
                (whole, feature)
            })
            .collect()
    }

    /// The places of the ends joints are on, and those pipes run to; and the
    /// components whose length such a run gives.
    fn joined_ends(&self) -> (BTreeSet<EndPlace>, BTreeSet<ComponentUid>) {
        let mut joined = BTreeSet::new();
        let mut runs: BTreeSet<ParamId> = BTreeSet::new();
        for entry in self.marker_features().iter().filter(|e| !e.suppressed) {
            match &entry.def {
                FeatureDef::Joint(joint) => {
                    for side in [&joint.a, &joint.b] {
                        joined.extend(self.end_places(
                            entry.component,
                            &side.occurrence.0,
                            &side.geometry,
                        ));
                    }
                }
                FeatureDef::BoundLength(bound) => {
                    let places = self.end_places(
                        entry.component,
                        &bound.to.occurrence.0,
                        &bound.to.geometry,
                    );
                    if !places.is_empty() {
                        runs.insert(bound.parameter);
                        joined.extend(places);
                    }
                }
                _ => {}
            }
        }
        let cut = self
            .marker_features()
            .iter()
            .filter(|entry| {
                matches!(&entry.def, FeatureDef::DerivedPart(def)
                    if def.parameters.values().any(|id| runs.contains(id)))
            })
            .map(|entry| entry.component)
            .collect();
        (joined, cut)
    }

    /// The frame of a joint origin in its own component; None for any other
    /// feature.
    fn joint_origin_frame(&self, feature: FeatureUid) -> Option<Transform> {
        let entry = self.state.entry(feature)?;
        if !matches!(entry.def, FeatureDef::JointOrigin(_)) {
            return None;
        }
        match self.datum(feature) {
            Some(Datum::Plane(plane)) => Some(frame(plane.origin, plane.x_axis, plane.normal())),
            _ => None,
        }
    }

    /// The pipe ends in the active component and in what is placed in it,
    /// in timeline order, each of its places apart.
    pub fn placed_ends(&self) -> Vec<PlacedEnd> {
        let a = &self.state.assembly;
        let host = crate::links::first_path(a, a.active, None).unwrap_or_default();
        let mut out = Vec::new();
        let mut places: Vec<EndPlace> = Vec::new();
        for entry in self.marker_features().iter().filter(|e| !e.suppressed) {
            let FeatureDef::JointOrigin(def) = &entry.def else {
                continue;
            };
            if (def.mount.as_ref()).is_none_or(|m| m.port.is_none() && m.thread.is_none()) {
                continue;
            }
            let Some(Ok(mut spec)) = evaluated_mount_of(
                &entry.name,
                def,
                &self.state.parameters,
                &self.state.features,
            ) else {
                continue;
            };
            let Some(end) = PipeEnd::of(&spec) else {
                continue;
            };
            spec.port = Some(end.port);
            let Some(local) = self.joint_origin_frame(entry.uid) else {
                continue;
            };
            for whole in a.paths_to(entry.component) {
                let Some(path) = whole.strip_prefix(host.as_slice()) else {
                    continue;
                };
                out.push(PlacedEnd {
                    path: path.to_vec(),
                    component: entry.component,
                    feature: entry.uid,
                    spec: spec.clone(),
                    local,
                    at: self.path_transform(path).after(&local),
                    free: true,
                });
                places.push((whole.clone(), entry.uid));
            }
        }
        if out.is_empty() {
            return out;
        }
        let (joined, cut) = self.joined_ends();
        for (end, place) in out.iter_mut().zip(&places) {
            end.free = !joined.contains(place)
                && !joined.iter().any(|(path, feature)| {
                    let is_end = places.iter().any(|(_, end)| end == feature);
                    *path == place.0
                        && self
                            .joint_origin_frame(*feature)
                            .is_some_and(|other| same_end(end, &other, is_end))
                });
        }
        // The far end of a pipe that runs to an end stands at that end.
        let far: Vec<bool> = out
            .iter()
            .map(|end| {
                let other_joined = |other: &PlacedEnd| {
                    other.path == end.path && other.feature != end.feature && !other.free
                };
                end.free && cut.contains(&end.component) && out.iter().any(other_joined)
            })
            .collect();
        for (end, far) in out.iter_mut().zip(far) {
            end.free &= !far;
        }
        out
    }

    /// What a click is for a piping component: a click anywhere on a placed
    /// one is its end nearest to the click, a free one before a joined one.
    pub fn picked_end(&self, at: &MountAt) -> Result<EndPick, ModelError> {
        let input = MountInput {
            frame: None,
            at: at.clone(),
            rotate: None,
            offset: None,
            gap: None,
            flip: false,
            size: None,
            frame_choice: None,
            size_kept: Vec::new(),
            aim: None,
        };
        let pick = self.pipe_pick(&input)?;
        let ends = self.placed_ends();
        let named = ends.iter().find(|end| {
            end.path == pick.path
                && (pick.geometry == GeomRef::Datum(end.feature)
                    || matches!(self.feature(end.feature).map(|f| &f.def),
                        Some(FeatureDef::JointOrigin(def)) if def.geometry == pick.geometry))
        });
        if let Some(end) = named {
            return Ok(EndPick::End(Box::new(end.clone())));
        }
        // (A plane or a frame that is none of its ends is no click on it.)
        let on_body = matches!(pick.geometry, GeomRef::Face { .. } | GeomRef::Edge { .. });
        // (A component of several, a loose flange, is clicked on any of them.)
        let whole = on_body.then(|| self.piping_at(&pick.path)).flatten();
        let of_click = |end: &PlacedEnd| match &whole {
            Some((path, _)) => end.path.starts_with(path),
            None => end.path == pick.path && end.component == pick.component,
        };
        let clicked = pick
            .point
            .map(|point| self.path_transform(&pick.path).apply_point(point));
        let nearest = ends
            .iter()
            .filter(|end| on_body && of_click(end))
            .map(|end| {
                let off = clicked.map_or(0.0, |point| distance(point, end.at.translation));
                (end, off)
            })
            .min_by(|(a, off_a), (b, off_b)| b.free.cmp(&a.free).then(off_a.total_cmp(off_b)));
        if let Some((end, _)) = nearest {
            return Ok(EndPick::End(Box::new(end.clone())));
        }
        if pick.flat {
            return Ok(EndPick::Flat);
        }
        // A round face or an edge: the hole or the round end it is of. An
        // edge may be of both, a tube's: the one of its own diameter.
        let read = |side| {
            self.hole_for(&input, "", Goes::Pipe(side))
                .ok()
                .flatten()
                .map(|found| found.hole)
        };
        let off = |hole: &HoleIs| {
            let own = match hole {
                HoleIs::Threaded(_, diameter) => *diameter,
                HoleIs::Plain(diameter) => Some(*diameter),
            };
            own.zip(pick.diameter).map_or(0.0, |(a, b)| (a - b).abs())
        };
        // (An outside end goes into a hole, an inside one onto a round end.)
        let hole = read(MountThreadSide::Outside).map(|h| (MountThreadSide::Inside, h));
        let round = read(MountThreadSide::Inside).map(|h| (MountThreadSide::Outside, h));
        let found = match (hole, round) {
            (Some(hole), Some(round)) => Some(if off(&round.1) < off(&hole.1) {
                round
            } else {
                hole
            }),
            (hole, round) => hole.or(round),
        };
        Ok(match found {
            Some((side, HoleIs::Threaded(thread, diameter))) => EndPick::Round {
                side,
                diameter: diameter.or(pick.diameter),
                thread: thread.nominal(),
            },
            Some((side, HoleIs::Plain(diameter))) => EndPick::Round {
                side,
                diameter: Some(diameter),
                thread: None,
            },
            None => EndPick::Round {
                side: MountThreadSide::Outside,
                diameter: pick.diameter,
                thread: None,
            },
        })
    }

    /// A component that is a pipe cut to length; None for any other.
    pub fn placed_pipe(&self, component: ComponentUid) -> Option<PlacedPiping> {
        self.placed_piping(component)
            .filter(|placed| placed.shape == PipeShape::Pipe && placed.length.is_some())
    }

    /// The piping component that a path leads to or into (a loose flange is
    /// a collar and a ring in one component): the occurrences to it, and
    /// what it is.
    pub fn piping_at(&self, path: &[OccurrenceUid]) -> Option<(Vec<OccurrenceUid>, PlacedPiping)> {
        (1..=path.len()).find_map(|n| {
            let component = self.state.assembly.occurrence(path[n - 1])?.component;
            Some((path[..n].to_vec(), self.placed_piping(component)?))
        })
    }

    /// What the piping component of an end is.
    pub fn end_piping(&self, end: &PlacedEnd) -> Option<PlacedPiping> {
        self.piping_at(&end.path)
            .map(|(_, placed)| placed)
            .or_else(|| self.placed_piping(end.component))
    }

    /// The library component that an end is in; None for one of no library.
    pub fn end_library(&self, end: &PlacedEnd) -> Option<&LibraryRef> {
        let a = &self.state.assembly;
        let on_path = end.path.iter().filter_map(|uid| a.occurrence(*uid));
        on_path
            .map(|o| o.component)
            .chain([end.component])
            .find_map(|component| a.component(component)?.library.as_ref())
    }

    /// What a component is as a piping component; None for one of no
    /// piping library.
    pub fn placed_piping(&self, component: ComponentUid) -> Option<PlacedPiping> {
        let source = match self.state.options_part(component) {
            Some(part) => match &self.state.entry(part)?.def {
                FeatureDef::DerivedPart(def) => def.source,
                _ => return None,
            },
            // A design of several components, linked with them.
            None => {
                let link = self.state.assembly.component(component)?.link.as_ref()?;
                link.tree.as_ref()?.options.as_ref()?.source
            }
        };
        let source = self.state.library_sources.get(source)?;
        let block = PipingBlock::of(source.piping.as_ref()?).ok()?;
        let options = self.component_options(component)?;
        let configured = &options.configured.as_ref()?.state;
        let mut texts = configured
            .configurations
            .designation_values(&configured.parameters);
        let length = block.length.as_ref().and_then(|length| {
            texts.remove(&length.parameter);
            let id = configured.parameters.find(&length.parameter)?;
            Some((length.parameter.clone(), configured.parameters.value(id)?))
        });
        Some(PlacedPiping {
            library: source.library.clone(),
            config: options.config.clone(),
            shape: *block.shape.of(&texts)?,
            material: block.material.of(&texts)?.trim().to_owned(),
            options: texts,
            length,
        })
    }
}
