// SPDX-License-Identifier: MIT
//! Derived part (mitcad#375, `reference/build.md`, "BUILD: profile assemblies"):
//! the first body of a component the BUILD tab placed, made from one of
//! the design's library sources (`crate::build::LibrarySources`). The
//! source's design is evaluated with the configuration row `config` and
//! the `parameters` set, its visible bodies are copied in (`<F>.b<i>`, in
//! the source's order, faces `<F>:part(<the source's face>)`; the part of a
//! linked component keeps each body's number while others come and go,
//! `Assembly::part_numbers`, mitcad#6305), and a
//! cut-to-length part's ends are cut: end A at z = 0 and end B at z = L,
//! by `angle` from square about the section axis `tilt`. The length is the
//! outer length, the long point (mitcad#443): each cut plane runs through
//! the section's outermost edge on its long side (the side the cut leans
//! away from) at the end, so the body never reaches past 0 and L, and its
//! short point is the section's width across the tilt times tan(angle)
//! shorter. The end faces are always `<F>:end_a` and `<F>:end_b`, cut or
//! not. Every `mount:<name>` joint origin of the source becomes a frame of
//! the feature, `<F>:mount(<name>)`, which joints and other features name
//! as `{"mount": ...}`. A part of a library design of several parts
//! (mitcad#2909, `bodies`) also gives the frames of its design's joints,
//! `<F>:mount(joint.F12.a)` (mitcad#2948), on which a joint between two of
//! its parts joins them where they are inserted.
//!
//! A library part or a linked design inserted with options is a derived
//! part too (mitcad#801, `crate::part_options`): its `parameters` may be
//! numbers or texts in its source's units, and the source's rules hold. A
//! constant the rules do not allow is moved (a warning); a value bound to
//! the design's parameters that breaks a rule fails the part with the
//! rule's name.
//!
//! A feature of the source that fails while other bodies of it remain is a
//! warning of the part with its reason (mitcad#7658,
//! `crate::source_failures`); a source that builds no body, or none of those
//! of one part of a design of several (mitcad#7202), fails the part with the
//! reason.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use super::extrude::Operation;
use super::wing_structure::record::WingMark;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo,
    FeatureOutput,
};
use super::{FeatureDef, References, is_false};
use crate::build::{BuildMeta, LibrarySourceDef, SourceId};
use crate::datum::Datum;
use crate::document::DocState;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::{BooleanOp, BoundingBox, Kernel};
use crate::parameters::ParamId;
use crate::part_options::PartValue;
use crate::profile::SketchFrame;
use crate::recompute::{Cache, FeatureResult, Read};
use crate::source_failures::{FailedFeature, SourceFailures, failed_features};
use crate::topo::FaceName;
use crate::transform::{PrimitiveShape, PrimitiveSpec, Transform};

/// The section axis an end's cut turns about; the cut's outward normal
/// leans towards +y (`x`), −y (`-x`), +x (`y`) or −x (`-y`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tilt {
    #[default]
    #[serde(rename = "x")]
    X,
    #[serde(rename = "-x")]
    MinusX,
    #[serde(rename = "y")]
    Y,
    #[serde(rename = "-y")]
    MinusY,
}

impl Tilt {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::MinusX => "-x",
            Self::Y => "y",
            Self::MinusY => "-y",
        }
    }

    /// The direction in the section the cut's normal leans towards.
    pub fn lean(self) -> [f64; 3] {
        match self {
            Self::X => [0.0, 1.0, 0.0],
            Self::MinusX => [0.0, -1.0, 0.0],
            Self::Y => [1.0, 0.0, 0.0],
            Self::MinusY => [-1.0, 0.0, 0.0],
        }
    }

    /// The tilt whose lean is nearest to a direction in the section (its
    /// x and y; z is left out); None for one along the axis.
    pub fn towards(direction: [f64; 3]) -> Option<Self> {
        let [x, y, _] = direction;
        if x.abs() < 1e-9 && y.abs() < 1e-9 {
            return None;
        }
        Some(if y.abs() >= x.abs() {
            if y > 0.0 { Self::X } else { Self::MinusX }
        } else if x > 0.0 {
            Self::Y
        } else {
            Self::MinusY
        })
    }
}

/// One end's cut: its angle from square (radians, below 90 degrees) and
/// the axis it turns about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndCut<P = ParamId> {
    pub angle: P,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt: Option<Tilt>,
    /// The cut leans in any direction instead of the tilt's (mitcad#8196, an
    /// end cut to a face): its turn about the part's z axis from +y
    /// ([`super::end_trim::turned_lean`]).
    #[serde(default = "no_value", skip_serializing_if = "Option::is_none")]
    pub turn_angle: Option<P>,
    /// Where the long point is across the section, along the way the cut
    /// leans, as it was measured; the section's own outermost edge without
    /// it.
    #[serde(default = "no_value", skip_serializing_if = "Option::is_none")]
    pub low: Option<P>,
}

fn no_value<P>() -> Option<P> {
    None
}

impl<P> EndCut<P> {
    /// A cut about one of the section's axes.
    pub fn about(angle: P, tilt: Option<Tilt>) -> Self {
        Self {
            angle,
            tilt,
            turn_angle: None,
            low: None,
        }
    }
}

/// The cuts of a cut-to-length part's ends; a missing end is square.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ends<P = ParamId> {
    #[serde(default = "no_cut", skip_serializing_if = "Option::is_none")]
    pub a: Option<EndCut<P>>,
    #[serde(default = "no_cut", skip_serializing_if = "Option::is_none")]
    pub b: Option<EndCut<P>>,
}

fn no_cut<P>() -> Option<EndCut<P>> {
    None
}

fn square<P>() -> Ends<P> {
    Ends { a: None, b: None }
}

impl<P> Ends<P> {
    pub fn is_square(&self) -> bool {
        self.a.is_none() && self.b.is_none()
    }

    pub fn end(&self, b: bool) -> Option<&EndCut<P>> {
        if b { self.b.as_ref() } else { self.a.as_ref() }
    }
}

fn new_body() -> Operation {
    Operation::NewBody
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedPartDef<P = ParamId> {
    pub source: SourceId,
    /// The source's configuration row; its default row when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<String>,
    /// Values of the source's user parameters, by their names.
    #[serde(default = "BTreeMap::new", skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, P>,
    #[serde(default = "square", skip_serializing_if = "Ends::is_square")]
    pub ends: Ends<P>,
    #[serde(default = "new_body")]
    pub operation: Operation,
    /// Joinery and rips (mitcad#478): boxes taken away after the ends.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub cuts: Vec<PartCut<P>>,
    /// The ends cut back square by an inward end cap's thickness
    /// (mitcad#2243): the body stops that much short of z = 0 or L, the
    /// length and the frames stay.
    #[serde(default = "CutBack::none", skip_serializing_if = "CutBack::is_none")]
    pub cut_back: CutBack<P>,
    /// Only the source's bodies of these names, in the source's order
    /// (mitcad#2909: one part of a library design of several parts, the
    /// manifest's `parts`); every body when empty.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<String>,
    /// The source's cosmetic threads built modeled (mitcad#6716, Modeled
    /// Threads, `crate::modeled_threads`). A design file has it at its top
    /// level, so that a MitCad without the choice opens the design.
    #[serde(default, skip_serializing_if = "is_false")]
    pub modeled_threads: bool,
}

/// How far an end is cut back (mitcad#2243), mm; a missing end is not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CutBack<P = ParamId> {
    #[serde(default = "no_back", skip_serializing_if = "Option::is_none")]
    pub a: Option<P>,
    #[serde(default = "no_back", skip_serializing_if = "Option::is_none")]
    pub b: Option<P>,
}

fn no_back<P>() -> Option<P> {
    None
}

impl<P> CutBack<P> {
    pub fn none() -> Self {
        Self { a: None, b: None }
    }

    pub fn is_none(&self) -> bool {
        self.a.is_none() && self.b.is_none()
    }

    pub fn end(&self, b: bool) -> Option<&P> {
        if b { self.b.as_ref() } else { self.a.as_ref() }
    }
}

/// A box a member's joinery (or a rip) takes away (mitcad#478): from
/// `origin` along `x`, `y` and their cross product by `size`, in the part's
/// coordinates; `with` and `junction` name the other member and the
/// junction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartCut<P = ParamId> {
    /// `housing`, `notch`, `half_lap`, `rip` or `birdsmouth` (mitcad#479).
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<ComponentUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub junction: Option<String>,
    pub origin: [P; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub size: [P; 3],
    /// The joinery's depth as it was asked for (to cut it anew).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
}

impl<P> DerivedPartDef<P> {
    pub const TYPE: &'static str = "derived_part";
    pub const BASE_NAME: &'static str = "DerivedComponent";

    // Written by hand: parameters, ends and cuts map under computed slots.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<DerivedPartDef<Q>, E> {
        let mut parameters = BTreeMap::new();
        for (name, value) in &self.parameters {
            parameters.insert(name.clone(), f(&format!("parameters.{name}"), value)?);
        }
        let mut end = |key: &str, cut: &Option<EndCut<P>>| -> Result<Option<EndCut<Q>>, E> {
            match cut {
                Some(cut) => {
                    let angle = f(&format!("ends.{key}.angle"), &cut.angle)?;
                    let mut more = |slot: &str, value: &Option<P>| -> Result<Option<Q>, E> {
                        value
                            .as_ref()
                            .map(|v| f(&format!("ends.{key}.{slot}"), v))
                            .transpose()
                    };
                    Ok(Some(EndCut {
                        angle,
                        tilt: cut.tilt,
                        turn_angle: more("turn_angle", &cut.turn_angle)?,
                        low: more("low", &cut.low)?,
                    }))
                }
                None => Ok(None),
            }
        };
        let ends = Ends {
            a: end("a", &self.ends.a)?,
            b: end("b", &self.ends.b)?,
        };
        let mut cuts = Vec::with_capacity(self.cuts.len());
        for (i, cut) in self.cuts.iter().enumerate() {
            let mut origin = Vec::with_capacity(3);
            let mut size = Vec::with_capacity(3);
            for k in 0..3 {
                origin.push(f(&format!("cuts.{i}.origin.{k}"), &cut.origin[k])?);
            }
            for k in 0..3 {
                size.push(f(&format!("cuts.{i}.size.{k}"), &cut.size[k])?);
            }
            let three = |v: Vec<Q>| -> [Q; 3] {
                let mut it = v.into_iter();
                let a = it.next().expect("three");
                let b = it.next().expect("three");
                let c = it.next().expect("three");
                [a, b, c]
            };
            cuts.push(PartCut {
                kind: cut.kind.clone(),
                with: cut.with,
                junction: cut.junction.clone(),
                origin: three(origin),
                x: cut.x,
                y: cut.y,
                size: three(size),
                depth: cut.depth,
            });
        }
        // An inward end cap's cut back (mitcad#2243), after the cuts.
        let mut back = |key: &str, value: &Option<P>| -> Result<Option<Q>, E> {
            value
                .as_ref()
                .map(|v| f(&format!("cut_back.{key}"), v))
                .transpose()
        };
        let cut_back = CutBack {
            a: back("a", &self.cut_back.a)?,
            b: back("b", &self.cut_back.b)?,
        };
        Ok(DerivedPartDef {
            source: self.source,
            config: self.config.clone(),
            parameters,
            ends,
            operation: self.operation,
            cuts,
            cut_back,
            bodies: self.bodies.clone(),
            modeled_threads: self.modeled_threads,
        })
    }
}

impl FeatureInfo for DerivedPartDef {
    fn references(&self) -> References {
        References::default()
    }

    fn check(&self, _ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.operation != Operation::NewBody {
            return Err("a derived part makes new bodies (operation new_body)".to_owned());
        }
        if let Some(name) = self
            .parameters
            .keys()
            .find(|n| !crate::expr::is_valid_name(n))
        {
            return Err(format!("{name} is no parameter name"));
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        for (end, cut) in [("A", &self.ends.a), ("B", &self.ends.b)] {
            if let Some(cut) = cut {
                check_angle(end, value(cut.angle))?;
            }
        }
        for cut in &self.cuts {
            if cut
                .size
                .iter()
                .any(|s| value(*s).is_nan() || value(*s) <= 0.0)
            {
                return Err(cut_size_not_positive(&cut.kind).to_owned());
            }
        }
        for (end, back) in [("A", self.cut_back.a), ("B", self.cut_back.b)] {
            if let Some(id) = back
                && (value(id).is_nan() || value(id) < 0.0)
            {
                return Err(format!("End {end}'s cut back must be zero or more"));
            }
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: its source's bodies and names and its cuts'
        // directions are read again.
        false
    }
}

/// A cut's size of zero or less, the cut named in words: a whole message
/// for each kind, so that each translates as one (mitcad#7920). A kind of a
/// newer file is "the cut": its identifier is no text for a person.
fn cut_size_not_positive(kind: &str) -> &'static str {
    match kind {
        "housing" => "the housing cut's size must be greater than zero",
        "notch" => "the notch cut's size must be greater than zero",
        "half_lap" => "the half-lap cut's size must be greater than zero",
        "rip" => "the rip cut's size must be greater than zero",
        "birdsmouth" => "the birdsmouth cut's size must be greater than zero",
        "dado" => "the dado cut's size must be greater than zero",
        "rabbet" => "the rabbet cut's size must be greater than zero",
        "groove" => "the groove cut's size must be greater than zero",
        "tongue" => "the tongue cut's size must be greater than zero",
        _ => "the cut's size must be greater than zero",
    }
}

/// An end's angle: from 0 up to (not including) 90 degrees.
fn check_angle(end: &str, angle: f64) -> Result<(), String> {
    if !(0.0..89.0_f64.to_radians()).contains(&angle) {
        return Err(format!(
            "End {end}: the cut's angle is {} degrees; it is from 0 up to 89",
            crate::build::round(angle.to_degrees())
        ));
    }
    Ok(())
}

impl<'a, K: Kernel> EvalContext<'a, K> {
    /// A library source of the design (mitcad#375), read for the cache.
    pub(crate) fn source(&mut self, id: SourceId) -> Result<&'a LibrarySourceDef, String> {
        let sources: &'a crate::build::LibrarySources = self.env.sources;
        let found = sources.get(id);
        self.reads
            .push(Read::Source(id, found.and_then(LibrarySourceDef::version)));
        found.ok_or_else(|| format!("library source {id} is not in the design"))
    }

    /// The numbers of this derived part's bodies, the bodies `sources` of
    /// its design (`Assembly::part_numbers`, mitcad#6305), read for the
    /// cache.
    fn part_numbers(&mut self, sources: &[String]) -> Vec<u32> {
        let numbers = self
            .env
            .assembly
            .part_numbers(self.component(), self.uid, sources);
        self.reads.push(Read::PartNumbers(
            self.uid,
            sources.to_vec(),
            numbers.clone(),
        ));
        numbers
    }
}

/// A source's design evaluated: its visible bodies placed in its
/// coordinates, their names, and its mount frames.
#[doc(hidden)]
#[derive(Clone)]
pub struct Evaluated<S> {
    pub bodies: Vec<S>,
    /// Each body's id in the source, when it is a body of the source's
    /// root component placed as it is (Convert to Features, mitcad#1815).
    pub ids: Vec<Option<BodyUid>>,
    /// Each body's name as the source names it (empty for a body it gives
    /// no name).
    pub names: Vec<String>,
    /// Each body as a design that links the source records it
    /// (`Instance::source_key`, mitcad#6301).
    pub sources: Vec<String>,
    /// What each body is to a wing's structure in the source (mitcad#7196,
    /// `Document::is_reference_body`): None for most.
    pub wings: Vec<Option<WingMark>>,
    pub mounts: BTreeMap<String, Transform>,
    /// The frames of the source's joints that hold, in its coordinates,
    /// by [`joint_frame_name`] (mitcad#2948): a part of a library design
    /// of several parts gives them as frames of its own, on which a joint
    /// between two of its parts joins them where they are inserted.
    pub joints: BTreeMap<String, Transform>,
    /// The source's features that failed and leave something out of the
    /// bodies (mitcad#7658): kept with them, so that every part evaluated
    /// from the same source and values warns.
    pub(crate) failed: Arc<Vec<FailedFeature>>,
}

/// A source's design in a part's row with the part's values, what it
/// evaluates to, and how many of its threads stayed cosmetic where they were
/// to be modeled (mitcad#6716).
#[doc(hidden)]
pub type SourceEvaluation<S> = (
    Arc<crate::part_options::ConfiguredSource>,
    Arc<Evaluated<S>>,
    usize,
);

/// All that a source's design in a part depends on within one recompute,
/// where a source id names one design.
#[derive(PartialEq)]
#[doc(hidden)]
pub struct SourceKey {
    source: SourceId,
    config: Option<String>,
    values: Vec<(String, PartValue)>,
    pinned: BTreeSet<String>,
    modeled_threads: bool,
}

/// The evaluations of sources one recompute keeps at the most: a frame's
/// fasteners are of a few rows and its members of a few lengths.
const KEPT_SOURCES: usize = 64;

/// The library sources one recompute has evaluated, the newest last
/// (mitcad#6088): a wall's 88 screws are one design in one row, evaluated
/// once for all of them. Shapes are never modified, so the parts share
/// them, each with face names of its own. Workers share it too
/// (`recompute/ahead.rs`); two that ask for the same design at the same
/// time may both evaluate it.
#[doc(hidden)]
pub struct SourceEvaluations<S>(Mutex<VecDeque<(SourceKey, SourceEvaluation<S>)>>);

impl<S> Default for SourceEvaluations<S> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<S> SourceEvaluations<S> {
    fn known(&self, key: &SourceKey) -> Option<SourceEvaluation<S>> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.iter()
            .find(|(k, _)| k == key)
            .map(|(_, (configured, evaluated, cosmetic))| {
                (Arc::clone(configured), Arc::clone(evaluated), *cosmetic)
            })
    }

    fn keep(&self, key: SourceKey, evaluation: SourceEvaluation<S>) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push_back((key, evaluation));
        while kept.len() > KEPT_SOURCES {
            kept.pop_front();
        }
    }
}

/// The name of the frame of a source's joint `joint` at its origin `a`
/// (or `b` when `b`) that a derived part of one of the source's parts
/// gives (mitcad#2948): `joint.F12.a`.
pub(crate) fn joint_frame_name(joint: FeatureUid, b: bool) -> String {
    format!("joint.{joint}.{}", if b { "b" } else { "a" })
}

impl<S> Evaluated<S> {
    /// The bodies have the numbers `numbers` (one per body, in order,
    /// mitcad#6305): their names and what they are in the source are listed
    /// by number, empty for a number no body has.
    fn list_by_number(&mut self, numbers: &[u32]) {
        for texts in [&mut self.names, &mut self.sources] {
            let mut listed = Vec::new();
            for (text, number) in std::mem::take(texts).into_iter().zip(numbers) {
                let at = *number as usize;
                if listed.len() <= at {
                    listed.resize_with(at + 1, String::new);
                }
                listed[at] = text;
            }
            *texts = listed;
        }
    }

    /// Only the bodies of these names, in their order (mitcad#2909: one
    /// part of a library design of several parts); all when `names` is
    /// empty. Returns how many of the names no body has.
    pub fn keep_named(&mut self, names: &[String]) -> usize {
        if names.is_empty() {
            return 0;
        }
        let keep: Vec<bool> = self.names.iter().map(|n| names.contains(n)).collect();
        let mut flags = keep.iter();
        self.bodies.retain(|_| *flags.next().unwrap_or(&false));
        let mut flags = keep.iter();
        self.ids.retain(|_| *flags.next().unwrap_or(&false));
        let mut flags = keep.iter();
        self.names.retain(|_| *flags.next().unwrap_or(&false));
        let mut flags = keep.iter();
        self.sources.retain(|_| *flags.next().unwrap_or(&false));
        let mut flags = keep.iter();
        self.wings.retain(|_| *flags.next().unwrap_or(&false));
        names.iter().filter(|n| !self.names.contains(n)).count()
    }
}

/// The source's state with the row and the parameters applied (numbers in
/// millimetres or radians), none of them moved by the source's rules
/// (`crate::part_options::configure` for texts and the cascade).
#[doc(hidden)]
pub fn configured(
    source: &LibrarySourceDef,
    config: Option<&str>,
    values: &[(String, PartValue)],
) -> Result<DocState, String> {
    let pinned: BTreeSet<String> = values.iter().map(|(name, _)| name.clone()).collect();
    Ok(crate::part_options::configure(source, config, values, &pinned)?.state)
}

/// Evaluates a source's state with the kernel.
#[doc(hidden)]
pub fn evaluate_source<K: Kernel>(
    kernel: &K,
    state: &DocState,
) -> Result<Evaluated<K::Shape>, String> {
    let result = crate::recompute::recompute(kernel, state, &mut Cache::default(), None)
        .map_err(|e| e.to_string())?;
    evaluated_as(kernel, state, &result)
}

/// [`evaluate_source`] with the source's threads modeled (mitcad#6716,
/// `crate::modeled_threads`): the design as it was evaluated, what it makes,
/// and how many of its threads stayed cosmetic.
#[doc(hidden)]
pub fn evaluate_source_modeled<K: Kernel>(
    kernel: &K,
    state: &DocState,
) -> Result<(DocState, Evaluated<K::Shape>, usize), String> {
    let mut cache = Cache::default();
    let modeled = crate::modeled_threads::modeled(state, &mut |state| {
        crate::recompute::recompute(kernel, state, &mut cache, None)
    })
    .map_err(|e| e.to_string())?;
    let evaluated = evaluated_as(kernel, &modeled.state, &modeled.result)?;
    Ok((modeled.state, evaluated, modeled.cosmetic))
}

/// What a source's state evaluated as `result` gives a part.
fn evaluated_as<K: Kernel>(
    kernel: &K,
    state: &DocState,
    result: &crate::recompute::Recomputed<K::Shape>,
) -> Result<Evaluated<K::Shape>, String> {
    let assembly = state.placed_assembly(&result.placements);
    let placement = |o: OccurrenceUid| {
        result
            .placements
            .get(&o)
            .copied()
            .unwrap_or(Transform::IDENTITY)
    };
    let owned = |c: ComponentUid| result.bodies_of(c);
    let mut bodies = Vec::new();
    let mut ids = Vec::new();
    let mut names = Vec::new();
    let mut sources = Vec::new();
    let mut wings = Vec::new();
    // Named as the design names them (its stored names, else `Body<n>`).
    let display = crate::document::display_names(state, result);
    for instance in assembly.instances(&placement, &owned) {
        let shown = state
            .body_attributes
            .get(&instance.body)
            .is_none_or(|b| b.visible);
        if !(instance.visible && shown) {
            continue;
        }
        let Some(shape) = result.bodies.get(&instance.body) else {
            continue;
        };
        ids.push(
            (instance.path.is_empty() && instance.transform.is_identity()).then_some(instance.body),
        );
        names.push(display.get(&instance.body).cloned().unwrap_or_default());
        sources.push(instance.source_key());
        wings.push(crate::document::wing_mark(
            state,
            result,
            instance.body,
            &instance.path,
        ));
        bodies.push(if instance.transform.is_identity() {
            shape.value.clone()
        } else {
            kernel
                .transform_shape(&shape.value, &instance.transform, None)
                .map_err(|e| e.to_string())?
        });
    }
    if bodies.is_empty() {
        let failed = result.results.iter().find_map(|r| {
            let entry = state.entry(r.uid)?;
            // (With its tail: its message, places and detail, mitcad#1612.)
            r.status.failure().map(|e| format!("{}: {e}", entry.name))
        });
        return Err(match failed {
            Some(failure) => format!("its design builds no bodies ({failure})"),
            None => "its design has no bodies to show".to_owned(),
        });
    }
    let mut mounts = BTreeMap::new();
    for entry in &state.features {
        // Named `mount:<name>`, or with a mount of its own (mitcad#525).
        let FeatureDef::JointOrigin(def) = &entry.def else {
            continue;
        };
        let Some(spec) = super::joint::mount_of(&entry.name, def) else {
            continue;
        };
        let name = spec.name.as_str();
        let Some(Datum::Plane(plane)) = result.datums.get(&entry.uid).map(|d| d.value) else {
            continue;
        };
        let local = crate::joints::frame(plane.origin, plane.x_axis, plane.normal());
        let at = if entry.component.is_root() {
            local
        } else {
            match assembly.paths_to(entry.component).first() {
                Some(path) => path
                    .iter()
                    .fold(Transform::IDENTITY, |t, o| t.after(&placement(*o)))
                    .after(&local),
                None => continue,
            }
        };
        mounts.insert(name.to_owned(), at);
    }
    // Its joints' frames (mitcad#2948): each origin's frame, moved by the
    // placements of the occurrences it lies in into the source's root.
    let holding: BTreeSet<FeatureUid> = result
        .results
        .iter()
        .filter(|r| r.status.is_ok())
        .map(|r| r.uid)
        .collect();
    let mut joints = BTreeMap::new();
    for entry in &state.features[..state.marker.min(state.features.len())] {
        let FeatureDef::Joint(def) = &entry.def else {
            continue;
        };
        if entry.suppressed || !holding.contains(&entry.uid) {
            continue;
        }
        let Some(base) = assembly.paths_to(entry.component).into_iter().next() else {
            continue;
        };
        for (b, origin) in [(false, &def.a), (true, &def.b)] {
            let Ok(local) = crate::joints::resolved_origin_frame(
                kernel,
                state,
                result,
                entry.component,
                origin,
            ) else {
                continue;
            };
            let at = base
                .iter()
                .chain(origin.occurrence.0.iter())
                .fold(Transform::IDENTITY, |t, o| t.after(&placement(*o)))
                .after(&local);
            joints.insert(joint_frame_name(entry.uid, b), at);
        }
    }
    Ok(Evaluated {
        bodies,
        ids,
        names,
        sources,
        wings,
        mounts,
        joints,
        failed: Arc::new(failed_features(state, result)),
    })
}

/// A derived part's mount frame in a recompute's results (for joints and
/// the document's queries), or the middle of one of its sides between its
/// slots (mitcad#2002, `build/side_middle.rs`).
pub(crate) fn mount_frame<S>(
    history: &[FeatureResult<S>],
    feature: FeatureUid,
    name: &str,
    label: &str,
) -> Result<Transform, String> {
    let result = history
        .iter()
        .find(|r| r.uid == feature)
        .ok_or_else(|| format!("{label} has no result at this point of the timeline"))?;
    if !result.status.is_ok() {
        return Err(format!("{label} has no frames: it failed"));
    }
    result
        .output
        .as_ref()
        .and_then(|o| o.extras.mounts.as_ref())
        .and_then(|m| crate::build::frame_or_side_middle(m, name))
        .ok_or_else(|| format!("{label} has no frame {name}"))
}

/// The box of all the shapes, None when the kernel cannot tell.
#[doc(hidden)]
pub fn bounds_of<K: Kernel>(kernel: &K, shapes: &[K::Shape]) -> Option<BoundingBox> {
    let mut all: Option<BoundingBox> = None;
    for shape in shapes {
        let b = kernel.bounding_box(shape).ok()??;
        all = Some(match all {
            Some(a) => a.union(&b),
            None => b,
        });
    }
    all
}

/// The faces of `shape` on the plane at height `z` facing `normal` (+z or
/// −z): a square end's faces.
#[doc(hidden)]
pub fn end_faces<K: Kernel>(kernel: &K, shape: &K::Shape, z: f64, up: bool) -> Vec<FaceName> {
    let Ok(faces) = kernel.faces(shape) else {
        return Vec::new();
    };
    let tolerance = 1e-6 * z.abs().max(1.0);
    let sign = if up { 1.0 } else { -1.0 };
    let mut out = Vec::new();
    for info in faces {
        for text in &info.names {
            let Ok(name) = text.parse::<FaceName>() else {
                continue;
            };
            if let Ok(crate::datum::SurfaceGeometry::Plane { origin, normal }) =
                kernel.face_geometry(shape, &name)
                && normal[2] * sign > 1.0 - 1e-9
                && (origin[2] - z).abs() <= tolerance
            {
                out.push(name);
            }
        }
    }
    out
}

/// A BUILD miter is linked when its angle is the edge frame's reference
/// parameter. An angle owned by Ends (including one typed as the same
/// number) keeps the hand-set tilt.
fn shared_mitre_tilt<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    mounts: &BTreeMap<String, Transform>,
    angle: ParamId,
    end: bool,
) -> Option<Tilt> {
    use super::bound_length::InComponent;
    use super::edge_frame::{MeetSide, START, mitre_axes};
    use super::geom_ref::GeomRef;
    use mitcad_vec3::dot;

    let frame = ctx.env.params.owner(angle)?;
    let frame_entry = ctx.env.feature(frame)?;
    let FeatureDef::EdgeFrame(def) = &frame_entry.def else {
        return None;
    };
    let (measured, meet) = if end {
        (def.end_angle, def.end_meets.as_ref())
    } else {
        (def.start_angle, def.start_meets.as_ref())
    };
    let meet = meet.filter(|m| m.to == MeetSide::Corner && measured == Some(angle))?;
    let member = ctx
        .env
        .assembly
        .component(ctx.component())?
        .build
        .as_ref()?;
    let FeatureDef::Joint(placement) = &ctx.env.feature(member.joint?)?.def else {
        return None;
    };
    if !matches!(&placement.b.geometry, GeomRef::Mount { feature, name } if *feature == frame && name == START)
    {
        return None;
    }
    let GeomRef::Mount { feature, name } = &placement.a.geometry else {
        return None;
    };
    if *feature != ctx.uid {
        return None;
    }
    let mut mount = *mounts.get(name)?;
    if let Some(override_a) = &placement.a.frame_override {
        mount = crate::joints::apply_override(&mount, override_a).ok()?;
    }
    let turn = placement
        .angle
        .map(|id| ctx.param(id))
        .transpose()
        .ok()?
        .unwrap_or(0.0);
    // Track the frame's output and its inputs even when the angle has the
    // same value on opposite sides of the line.
    let edge_frame = ctx.mount(frame, START).ok()?;
    let component =
        crate::joints::path_component(ctx.env.assembly, frame_entry.component, &def.occurrence.0)
            .ok()?;
    let mut resolver = InComponent { ctx, component };
    let (line, _, into) = mitre_axes(&mut resolver, &def.edge, def.reversed, end, meet).ok()?;
    let along = if def.reversed { -1.0 } else { 1.0 };
    let lean = [
        dot(into, line.x) * along,
        dot(into, line.n),
        dot(into, line.z) * along,
    ];
    let lean = match &placement.b.frame_override {
        Some(override_b)
            if override_b.x_axis.is_some()
                || override_b.z_axis.is_some()
                || override_b.relative.is_some() =>
        {
            let joint_frame = crate::joints::apply_override(&edge_frame, override_b).ok()?;
            crate::assembly::inverse(&joint_frame).apply_vector(edge_frame.apply_vector(lean))
        }
        _ => lean,
    };
    let relative = crate::joints::alignment(turn, 0.0, placement.flip);
    let local = mount.apply_vector(crate::assembly::inverse(&relative).apply_vector(lean));
    Tilt::towards(local)
}

impl<K: Kernel> Evaluate<K> for DerivedPartDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let source = ctx.source(self.source)?;
        // A section of a sketch of the design (mitcad#5762): its sketch and
        // region still there, read so that the part follows the sketch.
        if let Some(section) = &source.section {
            crate::build::sketch_section::check_section(ctx, section)
                .map_err(|e| format!("{}: {e}", source.label()))?;
        }
        let meta = match &source.build {
            Some(build) => BuildMeta::read(build)?,
            None => BuildMeta::default(),
        };
        let length_name = meta
            .length
            .as_ref()
            .map(|l| l.parameter.clone())
            .filter(|p| !p.is_empty());
        // Its values, numbers or texts (mitcad#801); those bound to the
        // design's parameters are never moved by the source's rules.
        let mut values = Vec::with_capacity(self.parameters.len());
        let mut pinned = BTreeSet::new();
        for (name, id) in &self.parameters {
            let value = if ctx.env.params.text(*id).is_some() {
                PartValue::Text(ctx.param_text(*id)?)
            } else {
                PartValue::Number(ctx.param(*id)?)
            };
            if crate::part_options::is_bound(ctx.env.params, *id, ctx.uid) {
                pinned.insert(name.clone());
            }
            values.push((name.clone(), value));
        }
        let mut angles = [0.0; 2];
        // Ends cut to a face (mitcad#8196): which way they lean, and where
        // their long points are.
        let mut turns = [None; 2];
        let mut lows = [None; 2];
        for (i, (end, cut)) in [("A", &self.ends.a), ("B", &self.ends.b)]
            .into_iter()
            .enumerate()
        {
            if let Some(cut) = cut {
                angles[i] = ctx.param(cut.angle)?;
                check_angle(end, angles[i])?;
                turns[i] = cut.turn_angle.map(|id| ctx.param(id)).transpose()?;
                lows[i] = cut.low.map(|id| ctx.param(id)).transpose()?;
            }
        }
        let angled = angles.map(|a| a > 1e-12);
        for i in 0..2 {
            if !angled[i] {
                turns[i] = None;
            }
        }
        // An inward end cap's cut back (mitcad#2243).
        let mut backs = [0.0; 2];
        for (i, back) in [self.cut_back.a, self.cut_back.b].into_iter().enumerate() {
            if let Some(id) = back {
                backs[i] = ctx.param(id)?;
                if backs[i].is_nan() || backs[i] < 0.0 {
                    return Err(format!(
                        "End {}'s cut back must be zero or more",
                        if i == 1 { "B" } else { "A" }
                    ));
                }
            }
        }
        let backed = backs.map(|b| b > 1e-12);
        if (backed[0] || backed[1]) && length_name.is_none() {
            return Err(format!(
                "{} is not cut to length: its ends cannot be cut back",
                source.label()
            ));
        }
        // The ends cut by a plane of their own rather than named as they are.
        let cut = [angled[0] || backed[0], angled[1] || backed[1]];
        if (angled[0] || angled[1]) && length_name.is_none() {
            return Err(format!(
                "{} is not cut to length: its ends cannot be cut",
                source.label()
            ));
        }
        let label = format!("{} ({})", source.label(), source.id);
        // The same design in the same row with the same values, evaluated
        // for another part of this recompute already (mitcad#6088).
        let evaluations = ctx.env.source_evaluations;
        let key = SourceKey {
            source: self.source,
            config: self.config.clone(),
            values,
            pinned,
            modeled_threads: self.modeled_threads,
        };
        let known = evaluations.known(&key);
        let configured = match &known {
            Some((configured, ..)) => Arc::clone(configured),
            None => Arc::new(
                crate::part_options::configure(
                    source,
                    key.config.as_deref(),
                    &key.values,
                    &key.pinned,
                )
                .map_err(|e| format!("{label}: {e}"))?,
            ),
        };
        // The source's rules (mitcad#801): a constant moved is a warning,
        // a bound value that breaks a rule fails the part.
        if let Some(broken) = &configured.broken {
            return Err(format!("{label}: {}", broken.text));
        }
        for moved in &configured.moves {
            ctx.warn(format!("{label}: {}", moved.text));
        }
        let state = &configured.state;
        let length = match &length_name {
            Some(name) => {
                let id = state.parameters.find(name).ok_or_else(|| {
                    format!("{label}: its length parameter {name} does not exist")
                })?;
                let length = state.parameters.value(id).unwrap_or(f64::NAN);
                // A length its parameter's limits clamp (mitcad#1950: the
                // shortest and longest of a library part cut to length) is
                // still said: the value asked for, before the limits.
                let asked = state
                    .parameters
                    .get(id)
                    .filter(|p| p.limited().is_some())
                    .map_or(length, |p| p.unclamped());
                if let Some(problem) = meta.length.as_ref().and_then(|l| l.outside(asked)) {
                    ctx.warn(problem);
                }
                Some(length)
            }
            None => None,
        };
        let kernel = ctx.kernel;
        let (evaluated, cosmetic) = match known {
            Some((_, evaluated, cosmetic)) => (evaluated, cosmetic),
            None => {
                let made = if self.modeled_threads {
                    evaluate_source_modeled(kernel, state)
                        .map(|(_, evaluated, cosmetic)| (evaluated, cosmetic))
                } else {
                    evaluate_source(kernel, state).map(|evaluated| (evaluated, 0))
                };
                let (evaluated, cosmetic) = made.map_err(|e| format!("{label}: {e}"))?;
                let evaluated = Arc::new(evaluated);
                evaluations.keep(
                    key,
                    (Arc::clone(&configured), Arc::clone(&evaluated), cosmetic),
                );
                (evaluated, cosmetic)
            }
        };
        // Its threads that stay cosmetic (mitcad#6716).
        if let Some(kept) = crate::modeled_threads::kept_text(cosmetic) {
            ctx.warn(kept);
        }
        let mut at_length = Evaluated::clone(&evaluated);
        // One part of a library design of several parts (mitcad#2909).
        let missing = at_length.keep_named(&self.bodies);
        // Its design has a body it could not build (mitcad#7202): the
        // failure is said, not that the body is gone.
        let unbuilt = |name: &String| {
            if at_length.names.contains(name) {
                return None;
            }
            evaluated.failed.iter().find(|f| f.loses_named(name))
        };
        if !self.bodies.is_empty() && at_length.bodies.is_empty() {
            return Err(match self.bodies.iter().find_map(unbuilt) {
                Some(failed) => format!(
                    "{label}: its design builds none of the bodies of this part ({})",
                    failed.failure.reason()
                ),
                None => format!(
                    "{label}: its design shows none of the bodies of this part in these options"
                ),
            });
        }
        let missing = missing - self.bodies.iter().filter_map(unbuilt).count();
        if missing > 0 {
            ctx.warn(format!(
                "{label}: {missing} of the bodies this part names are not in its design in \
                 these options"
            ));
        }
        // What failed in its design (mitcad#7658): the rest of it is
        // placed, with a warning for each feature that is missing.
        let name = source.label();
        let failures: Vec<_> = evaluated
            .failed
            .iter()
            .filter(|failed| failed.concerns_named(&self.bodies))
            .map(|failed| failed.failure.clone())
            .collect();
        for failure in &failures {
            ctx.warn(failure.warning(&name));
        }
        let source_failures = (!failures.is_empty()).then(|| {
            Arc::new(SourceFailures {
                source: name,
                failures,
            })
        });
        // A part's frames of its design's joints (mitcad#2948), which a
        // joint between it and another part of the design stands on.
        if !self.bodies.is_empty() {
            let joints = std::mem::take(&mut at_length.joints);
            at_length.mounts.extend(joints);
        }
        // A body keeps its number while a value takes others away
        // (mitcad#6305).
        let numbers = ctx.part_numbers(&at_length.sources);
        at_length.list_by_number(&numbers);
        let wing_bodies = numbers
            .iter()
            .zip(&at_length.wings)
            .filter_map(|(number, mark)| Some((*number, mark.clone()?)))
            .collect();
        let tilts = [false, true].map(|end| {
            self.ends.end(end).map(|cut| {
                // Of a cut that leans in any direction, the nearest one.
                if let Some(turn) = turns[usize::from(end)] {
                    return Tilt::towards(super::end_trim::turned_lean(turn)).unwrap_or_default();
                }
                shared_mitre_tilt(ctx, &at_length.mounts, cut.angle, end)
                    .unwrap_or_else(|| cut.tilt.unwrap_or_default())
            })
        });
        let bodies = at_length.bodies;
        // The section's bounds, where the angled ends' long sides are; the
        // cuts take away material only, the body stays within its length.
        let section = if angled[0] || angled[1] {
            bounds_of(kernel, &bodies)
        } else {
            None
        };
        // The length is to the long point the cut was measured with: a
        // section that has grown past it since would be cut wrong.
        for end in 0..2 {
            if let (true, Some(low), Some(s)) = (angled[end], lows[end], &section) {
                let lean = turns[end].map_or_else(
                    || tilts[end].unwrap_or_default().lean(),
                    super::end_trim::turned_lean,
                );
                let section = [s.min[0], s.max[0], s.min[1], s.max[1]];
                if super::end_trim::lowest(&section, lean) < low - 1e-6 {
                    return Err(crate::notice::said(
                        "its section has changed since its end was trimmed: trim the end again",
                        format!(
                            "End {}: the section passes the cut's long point",
                            ["A", "B"][end]
                        ),
                    ));
                }
            }
        }
        let uid = ctx.uid;
        let prefix = format!("{uid}:part");
        let end_name = |b: bool| FaceName::new(uid, if b { "end_b" } else { "end_a" }, None);
        let mut changes = Vec::with_capacity(bodies.len());
        for (body, number) in bodies.iter().zip(numbers) {
            // Square ends take the end names; angled ones get them from
            // their cuts.
            let mut renames = Vec::new();
            if let Some(length) = length {
                for (b, z) in [(false, 0.0), (true, length)] {
                    if !cut[usize::from(b)] {
                        for face in end_faces(kernel, body, z, b) {
                            renames.push((face, end_name(b)));
                        }
                    }
                }
            }
            let mut shape = kernel
                .rename_faces(body, &prefix, &renames)
                .map_err(|e| format!("{label}: {e}"))?;
            if let Some(length) = length {
                for b in [false, true] {
                    let end = usize::from(b);
                    if !cut[end] {
                        continue;
                    }
                    let (mut point, normal) = if angled[end] {
                        let tilt = tilts[end].unwrap_or_default();
                        turned_end_plane(
                            section.as_ref(),
                            b,
                            length,
                            angles[end],
                            turns[end].map_or_else(|| tilt.lean(), super::end_trim::turned_lean),
                            lows[end],
                        )
                        .ok_or("the cut has no normal")?
                    } else {
                        (
                            [0.0, 0.0, if b { length } else { 0.0 }],
                            [0.0, 0.0, if b { 1.0 } else { -1.0 }],
                        )
                    };
                    // Cut back (mitcad#2243): the plane moved in along the axis.
                    point[2] += if b { -backs[end] } else { backs[end] };
                    shape = cut_end(ctx, &shape, b, length, (point, normal))?;
                }
            }
            // Joinery and rips (mitcad#478).
            for (k, cut) in self.cuts.iter().enumerate() {
                let origin = [
                    ctx.param(cut.origin[0])?,
                    ctx.param(cut.origin[1])?,
                    ctx.param(cut.origin[2])?,
                ];
                let size = [
                    ctx.param(cut.size[0])?,
                    ctx.param(cut.size[1])?,
                    ctx.param(cut.size[2])?,
                ];
                shape = cut_box(ctx, &shape, k, &cut.kind, origin, cut.x, cut.y, size)?;
            }
            changes.push(BodyChange::Set(BodyUid::new(uid, number), shape));
        }
        Ok(FeatureOutput {
            changes,
            extras: Extras {
                source_bodies: at_length.sources,
                end_tilts: tilts,
                end_turns: turns,
                source_names: at_length.names,
                source_failures,
                wing_bodies,
                ..Extras::of_mounts(at_length.mounts)
            },
            ..FeatureOutput::default()
        })
    }
}

/// The plane end B (`b`) or A of a part `length` long is cut by, as a
/// point on it and its outward normal (mitcad#443): the normal leans from
/// the end's axis by `angle` towards the tilt's side, and the plane runs
/// through the section's outermost edge on the other side, the long side,
/// at the end (z = 0 or `length`), so the long point is the length. With
/// no `section` bounds known it runs through the end's centre.
#[doc(hidden)]
pub fn end_plane(
    section: Option<&BoundingBox>,
    b: bool,
    length: f64,
    angle: f64,
    tilt: Tilt,
) -> Option<([f64; 3], [f64; 3])> {
    turned_end_plane(section, b, length, angle, tilt.lean(), None)
}

/// [`end_plane`] of a cut that leans in any direction `lean` across the
/// axis (mitcad#8196), its long point `low` along it where that is known.
#[doc(hidden)]
pub fn turned_end_plane(
    section: Option<&BoundingBox>,
    b: bool,
    length: f64,
    angle: f64,
    lean: [f64; 3],
    low: Option<f64>,
) -> Option<([f64; 3], [f64; 3])> {
    use crate::build::{add, scale, unit};
    let axis = [0.0, 0.0, if b { 1.0 } else { -1.0 }];
    let normal = unit(add(scale(axis, angle.cos()), scale(lean, angle.sin())))?;
    // The least of the section along the lean: its long side.
    let long = low.unwrap_or_else(|| {
        section.map_or(0.0, |s| {
            super::end_trim::lowest(&[s.min[0], s.max[0], s.min[1], s.max[1]], lean)
        })
    });
    let mut point = scale(lean, long);
    point[2] = if b { length } else { 0.0 };
    Some((point, normal))
}

/// Cuts end B (`b`) or A of a body by the plane `(point, normal)`, taking
/// away what is beyond it along the normal; the cut face is the end's face.
fn cut_end<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: &K::Shape,
    b: bool,
    length: f64,
    (centre, normal): ([f64; 3], [f64; 3]),
) -> Result<K::Shape, String> {
    let uid = ctx.uid;
    let end = if b { "B" } else { "A" };
    let kernel = ctx.kernel;
    let failed = |e: crate::kernel::KernelError| format!("End {end}: {e}");
    let tool = end_tool(kernel, uid, b, length, (centre, normal)).map_err(failed)?;
    let output = ctx
        .boolean(BooleanOp::Cut, &[body], &tool)
        .map_err(failed)?;
    if !output.touched.first().copied().unwrap_or(false) {
        ctx.warn(format!("End {end}: the cut does not meet the component"));
        return Ok(body.clone());
    }
    let mut pieces = output
        .pieces
        .into_iter()
        .filter(|p| p.sources.contains(&0))
        .map(|p| p.shape);
    let first = pieces
        .next()
        .ok_or_else(|| format!("End {end}: the cut leaves nothing of the component"))?;
    if pieces.next().is_some() {
        ctx.warn(format!(
            "End {end}: the cut parts the body; its first piece is kept"
        ));
    }
    Ok(first)
}

/// Takes a joinery box away from a body (mitcad#478); the tool's faces are
/// named `<F>:joint_<k>(...)`.
#[allow(clippy::too_many_arguments)]
fn cut_box<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: &K::Shape,
    k: usize,
    kind: &str,
    origin: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    size: [f64; 3],
) -> Result<K::Shape, String> {
    let uid = ctx.uid;
    let kernel = ctx.kernel;
    let failed = |e: crate::kernel::KernelError| cut_failed(kind, &e);
    let spec = PrimitiveSpec {
        feature: uid,
        frame: SketchFrame {
            origin,
            x_axis: x,
            y_axis: y,
        },
        shape: PrimitiveShape::Box {
            length: size[0],
            width: size[1],
            height: size[2],
        },
    };
    let tool = kernel.primitive(&spec).map_err(failed)?;
    let tool = kernel
        .rename_faces(&tool, &format!("{uid}:joint_{k}"), &[])
        .map_err(failed)?;
    let output = ctx
        .boolean(BooleanOp::Cut, &[body], &tool)
        .map_err(failed)?;
    if !output.touched.first().copied().unwrap_or(false) {
        ctx.warn(cut_misses(kind));
        return Ok(body.clone());
    }
    output
        .pieces
        .into_iter()
        .find(|p| p.sources.contains(&0))
        .map(|p| p.shape)
        .ok_or_else(|| cut_leaves_nothing(kind).to_owned())
}

// What a joinery cut says (mitcad#7900): the cut named in words, a whole
// message for each kind, so that each translates as one (mitcad#7742). A
// kind from a newer file is "the cut": its identifier is no text for a
// person.

/// The kernel could not make the cut.
fn cut_failed(kind: &str, e: &crate::kernel::KernelError) -> String {
    match kind {
        "housing" => format!("the housing cut: {e}"),
        "notch" => format!("the notch cut: {e}"),
        "half_lap" => format!("the half-lap cut: {e}"),
        "rip" => format!("the rip cut: {e}"),
        "birdsmouth" => format!("the birdsmouth cut: {e}"),
        _ => format!("the cut failed: {e}"),
    }
}

/// The cut takes nothing away.
fn cut_misses(kind: &str) -> &'static str {
    match kind {
        "housing" => "the housing cut does not meet the component",
        "notch" => "the notch cut does not meet the component",
        "half_lap" => "the half-lap cut does not meet the component",
        "rip" => "the rip cut does not meet the component",
        "birdsmouth" => "the birdsmouth cut does not meet the component",
        _ => "the cut does not meet the component",
    }
}

/// The cut takes everything away.
fn cut_leaves_nothing(kind: &str) -> &'static str {
    match kind {
        "housing" => "the housing cut leaves nothing of the component",
        "notch" => "the notch cut leaves nothing of the component",
        "half_lap" => "the half-lap cut leaves nothing of the component",
        "rip" => "the rip cut leaves nothing of the component",
        "birdsmouth" => "the birdsmouth cut leaves nothing of the component",
        _ => "the cut leaves nothing of the component",
    }
}

/// The tool an end's cut takes away: a box beyond the plane `(point,
/// normal)`, its face on the plane named the end's (`<F>:end_a`,
/// `<F>:end_b`).
#[doc(hidden)]
pub fn end_tool<K: Kernel>(
    kernel: &K,
    uid: FeatureUid,
    b: bool,
    length: f64,
    (centre, normal): ([f64; 3], [f64; 3]),
) -> Result<K::Shape, crate::kernel::KernelError> {
    use crate::build::{add, cross, norm, perpendicular, scale};
    let key = if b { "b" } else { "a" };
    let size = 4.0 * (length.abs() + 1000.0);
    let u = perpendicular(normal);
    let v = cross(normal, u);
    let corner = add(centre, add(scale(u, -size / 2.0), scale(v, -size / 2.0)));
    debug_assert!(norm(v) > 0.5);
    let spec = PrimitiveSpec {
        feature: uid,
        frame: SketchFrame {
            origin: corner,
            x_axis: u,
            y_axis: v,
        },
        shape: PrimitiveShape::Box {
            length: size,
            width: size,
            height: size,
        },
    };
    let tool = kernel.primitive(&spec)?;
    let end = FaceName::new(uid, if b { "end_b" } else { "end_a" }, None);
    kernel.rename_faces(
        &tool,
        &format!("{uid}:cut_{key}"),
        &[(FaceName::new(uid, "bottom", None), end)],
    )
}

/// The mount frames of a derived part, shared by the results.
pub(crate) type Mounts = Arc<BTreeMap<String, Transform>>;
