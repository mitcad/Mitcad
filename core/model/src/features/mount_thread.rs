// SPDX-License-Identifier: MIT
//! The threaded end of a connection point (mitcad#6756;
//! `reference/linked-designs.md`, "Threaded ends"): a mount frame's
//! `thread` says that the frame is on an outside or an inside thread,
//! which thread it is, how much of it can be used, where its shoulder or
//! its rim is along the frame's z (which points out of the part, as every
//! hole's and shaft's does), and the gap a joint leaves there by default.
//! A joint of an outside and an inside end stands by them
//! ([`crate::thread_seat`]).
//!
//! The thread's size is given (`designation`), or read from the design's
//! thread features (`features`: the first that is not suppressed, so that
//! a part with a feature per size gives the size of its row), so that it is
//! written once. A frame read for another design ([`MountThread::read`])
//! has the size itself instead of the features.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::hole::{HoleThread, scaled_thread_size};
use super::joint::{MountText, MountValue, param_number};
use super::pattern::none;
use super::thread::CustomSize;
use super::thread_table::{self, ThreadData, ThreadStandard};
use super::{CheckContext, FeatureDef, FeatureEntry, ThreadDef, ValueInput, is_false};
use crate::body_history::{defined_scale, size_factor};
use crate::ids::FeatureUid;
use crate::parameters::{ParamId, Parameters};

/// Which side of a threaded joint an end is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MountThreadSide {
    /// A thread on the outside of the part (a pipe, a plug, a screw).
    Outside,
    /// A thread in the part (a socket, a nut, a tapped hole).
    Inside,
}

impl MountThreadSide {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Outside => "outside",
            Self::Inside => "inside",
        }
    }
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn one() -> u32 {
    1
}

fn is_one(value: &u32) -> bool {
    *value == 1
}

/// A connection point's threaded end. Positions are mm along the frame's z
/// from its origin; each value is a number or a value of the design's
/// parameters ([`MountValue`], [`MountText`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountThread<P = ValueInput> {
    pub side: MountThreadSide,
    /// The thread features (or tapped holes) of the design its size is
    /// read from: the first that is not suppressed. Not with a
    /// `designation`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<FeatureUid>,
    /// The size's standard; without it the first standard that has the
    /// designation (`R 1/2`, `Rp 1/2` and `M10x1.5` name theirs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard: Option<ThreadStandard>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub designation: Option<MountText<P>>,
    /// A size of no table: its major diameter and pitch, mm; `standard` is
    /// then the one its profile follows.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub major: Option<MountValue<P>>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub pitch: Option<MountValue<P>>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub right_handed: bool,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub starts: u32,
    /// The usable length of the thread, mm: an outside end's back from its
    /// free end, an inside end's in from its rim.
    pub length: MountValue<P>,
    /// An outside end's shoulder; without one (a pipe's cut thread) it goes
    /// in by the smaller of the two usable lengths.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub shoulder: Option<MountValue<P>>,
    /// An inside end's rim; at the frame without.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub rim: Option<MountValue<P>>,
    /// An inside thread open at its far end (a nut's): an outside end may
    /// come out of it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub through: bool,
    /// How far a joint leaves the shoulder off the rim when it gives no Gap
    /// of its own, mm.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub gap: Option<MountValue<P>>,
}

impl<P> MountThread<P> {
    /// The thread with its values mapped; `f` gets each one's slot
    /// (`mount.thread.length`).
    pub(super) fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<MountThread<Q>, E> {
        let mut value = |slot: &str, v: &Option<MountValue<P>>| {
            v.as_ref().map(|v| v.map_param(slot, f)).transpose()
        };
        let major = value("mount.thread.major", &self.major)?;
        let pitch = value("mount.thread.pitch", &self.pitch)?;
        let shoulder = value("mount.thread.shoulder", &self.shoulder)?;
        let rim = value("mount.thread.rim", &self.rim)?;
        let gap = value("mount.thread.gap", &self.gap)?;
        Ok(MountThread {
            side: self.side,
            features: self.features.clone(),
            standard: self.standard,
            designation: self
                .designation
                .as_ref()
                .map(|t| t.map_param("mount.thread.designation", f))
                .transpose()?,
            major,
            pitch,
            right_handed: self.right_handed,
            starts: self.starts,
            length: self.length.map_param("mount.thread.length", f)?,
            shoulder,
            rim,
            through: self.through,
            gap,
        })
    }

    /// The thread with its values as numbers and its designation as a
    /// name, the parameters' read by `value` and `text`; not checked.
    pub(super) fn values(
        &self,
        value: &mut dyn FnMut(&P) -> Result<f64, String>,
        text: &mut dyn FnMut(&P) -> Result<String, String>,
    ) -> Result<MountThread, String> {
        let mut number = |v: &MountValue<P>| -> Result<MountValue, String> {
            Ok(MountValue::Number(match v {
                MountValue::Number(n) => *n,
                MountValue::Param(p) => value(p)?,
            }))
        };
        let mut optional = |v: &Option<MountValue<P>>| v.as_ref().map(&mut number).transpose();
        let major = optional(&self.major)?;
        let pitch = optional(&self.pitch)?;
        let shoulder = optional(&self.shoulder)?;
        let rim = optional(&self.rim)?;
        let gap = optional(&self.gap)?;
        let length = number(&self.length)?;
        Ok(MountThread {
            side: self.side,
            features: self.features.clone(),
            standard: self.standard,
            designation: self
                .designation
                .as_ref()
                .map(|t| t.value(text))
                .transpose()?,
            major,
            pitch,
            right_handed: self.right_handed,
            starts: self.starts,
            length,
            shoulder,
            rim,
            through: self.through,
            gap,
        })
    }

    /// Whether a value of it is a parameter's.
    pub(super) fn has_params(&self) -> bool {
        [
            &self.major,
            &self.pitch,
            &self.shoulder,
            &self.rim,
            &self.gap,
        ]
        .into_iter()
        .flatten()
        .chain([&self.length])
        .any(|v| matches!(v, MountValue::Param(_)))
            || matches!(self.designation, Some(MountText::Param { .. }))
    }

    pub fn length_mm(&self) -> Option<f64> {
        self.length.number()
    }

    pub fn shoulder_mm(&self) -> Option<f64> {
        self.shoulder.as_ref().and_then(MountValue::number)
    }

    pub fn rim_mm(&self) -> Option<f64> {
        self.rim.as_ref().and_then(MountValue::number)
    }

    pub fn gap_mm(&self) -> Option<f64> {
        self.gap.as_ref().and_then(MountValue::number)
    }

    /// The designation when it is a name (always, once evaluated).
    pub fn designation_name(&self) -> Option<&str> {
        self.designation.as_ref().and_then(MountText::name)
    }

    /// What is wrong with it by itself, a parameter's value checked when it
    /// is evaluated.
    pub(super) fn check(&self) -> Result<(), String> {
        let given = |v: &Option<MountValue<P>>| v.as_ref().and_then(MountValue::number);
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if self.length.number().is_some_and(|l| !positive(l)) {
            return Err("the usable length of the thread is a length above 0".to_owned());
        }
        match self.side {
            MountThreadSide::Outside if self.rim.is_some() || self.through => {
                return Err("an outside thread has no rim: give its shoulder".to_owned());
            }
            MountThreadSide::Inside if self.shoulder.is_some() => {
                return Err("an inside thread has no shoulder: give its rim".to_owned());
            }
            _ => {}
        }
        if [given(&self.shoulder), given(&self.rim)]
            .into_iter()
            .flatten()
            .any(|v| !v.is_finite())
        {
            return Err("the place of the shoulder or the rim is a length".to_owned());
        }
        if given(&self.gap).is_some_and(|g| !(g.is_finite() && g >= 0.0)) {
            return Err("the gap of a threaded end is 0 or more".to_owned());
        }
        if self.starts == 0 {
            return Err("a thread has at least one start".to_owned());
        }
        if !self.features.is_empty() && (self.designation.is_some() || self.major.is_some()) {
            return Err(
                "a threaded end takes its size from its thread features or gives it, not both"
                    .to_owned(),
            );
        }
        if self.major.is_some() != self.pitch.is_some() {
            return Err(
                "a thread size of its own gives its major diameter and its pitch".to_owned(),
            );
        }
        if [given(&self.major), given(&self.pitch)]
            .into_iter()
            .flatten()
            .any(|v| !positive(v))
        {
            return Err("the thread's major diameter and pitch are lengths above 0".to_owned());
        }
        if self.major.is_none()
            && let Some(name) = self.designation.as_ref().and_then(MountText::name)
        {
            size_named(self.standard, name)?;
        }
        Ok(())
    }

    /// Has the size its features give now as its own instead of them: of a
    /// design whose thread features go (Discard History).
    pub(crate) fn keep_size(&mut self, features: &[Arc<FeatureEntry>], params: &Parameters) {
        let mut size = MountThread::<ValueInput> {
            side: self.side,
            features: std::mem::take(&mut self.features),
            standard: self.standard,
            designation: None,
            major: None,
            pitch: None,
            right_handed: self.right_handed,
            starts: self.starts,
            length: MountValue::Number(1.0),
            shoulder: None,
            rim: None,
            through: false,
            gap: None,
        };
        size.read(features, params);
        let size = size.numbers::<P>();
        self.standard = size.standard;
        self.designation = size.designation;
        self.major = size.major;
        self.pitch = size.pitch;
        self.right_handed = size.right_handed;
        self.starts = size.starts;
    }

    /// The features its size is read from are threads of the design.
    pub(super) fn check_features(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        for uid in &self.features {
            if !has_thread(&ctx.feature(*uid)?.def) {
                return Err("a feature a threaded end takes its size from has no thread".to_owned());
            }
        }
        Ok(())
    }
}

/// Whether a feature gives a thread's size: a thread feature, a tapped
/// hole.
fn has_thread(def: &FeatureDef) -> bool {
    match def {
        FeatureDef::Thread(_) => true,
        FeatureDef::Hole(hole) => hole.thread.is_some(),
        _ => false,
    }
}

/// A size by its designation, of `standard`, or of the first standard that
/// has it.
fn size_named(standard: Option<ThreadStandard>, name: &str) -> Result<ThreadData, String> {
    match standard {
        Some(standard) => thread_table::lookup(standard, name),
        None => ThreadStandard::ALL
            .into_iter()
            .find_map(|standard| thread_table::lookup(standard, name).ok())
            .ok_or_else(|| format!("no thread standard has the size {name}")),
    }
}

/// What a thread's fit is judged by.
#[derive(Debug, Clone, PartialEq)]
pub struct NominalThread {
    /// The standard whose profile it follows.
    pub basis: ThreadStandard,
    pub major: f64,
    pub pitch: f64,
    pub starts: u32,
    pub right_handed: bool,
}

impl MountThread {
    /// The thread with its values as numbers in any form, for a joint
    /// origin of another design: without the features it was read from.
    pub(super) fn numbers<Q>(&self) -> MountThread<Q> {
        let one = |v: &MountValue| {
            MountValue::Number(match v {
                MountValue::Number(n) | MountValue::Param(ValueInput::Number(n)) => *n,
                MountValue::Param(ValueInput::Name(_)) => f64::NAN,
            })
        };
        MountThread {
            side: self.side,
            features: Vec::new(),
            standard: self.standard,
            designation: self
                .designation_name()
                .map(|name| MountText::Name(name.to_owned())),
            major: self.major.as_ref().map(one),
            pitch: self.pitch.as_ref().map(one),
            right_handed: self.right_handed,
            starts: self.starts,
            length: one(&self.length),
            shoulder: self.shoulder.as_ref().map(one),
            rim: self.rim.as_ref().map(one),
            through: self.through,
            gap: self.gap.as_ref().map(one),
        }
    }

    /// Takes the size of the first of its thread features that is not
    /// suppressed, in place of the features; none known where they give
    /// none. In a body that later features scale it is the size it has there
    /// (mitcad#7249); none known where they scale it more one way than
    /// another, or to where its series has no size.
    pub fn read(&mut self, features: &[Arc<FeatureEntry>], params: &Parameters) {
        let Some(by) = self.read_given(features, params) else {
            return;
        };
        match defined_scale(features, params, by) {
            Some(scale) => self.resize(size_factor(scale)),
            None => self.forget_size(),
        }
    }

    /// Takes the thread at the size of its series that one scaled by `factor`
    /// has, a custom one's major diameter times it (mitcad#7249).
    pub(crate) fn resize(&mut self, factor: f64) {
        if factor == 1.0 {
            return;
        }
        let own = |v: &Option<MountValue>| v.as_ref().and_then(MountValue::number);
        if let (Some(major), Some(_)) = (own(&self.major), own(&self.pitch)) {
            self.major = Some(MountValue::Number(major * factor));
            return;
        }
        let sized = self
            .designation_name()
            .and_then(|name| size_named(self.standard, name).ok())
            .and_then(|data| {
                scaled_thread_size(data.standard, None::<&CustomSize>, &data, factor).ok()
            });
        match sized {
            Some(data) => {
                self.standard = Some(data.standard);
                self.designation = Some(MountText::Name(data.designation));
            }
            None => self.forget_size(),
        }
    }

    fn forget_size(&mut self) {
        self.designation = None;
        self.major = None;
        self.pitch = None;
    }

    /// [`Self::read`] of the size the feature was given, whatever scaled its
    /// body since; the feature.
    pub(crate) fn read_given(
        &mut self,
        features: &[Arc<FeatureEntry>],
        params: &Parameters,
    ) -> Option<FeatureUid> {
        let wanted = std::mem::take(&mut self.features);
        let found = wanted
            .iter()
            .filter_map(|uid| features.iter().find(|entry| entry.uid == *uid))
            .find(|entry| !entry.suppressed && has_thread(&entry.def));
        let entry = found?;
        match &entry.def {
            FeatureDef::Thread(ThreadDef {
                thread,
                custom,
                starts,
                ..
            }) => {
                self.standard = Some(thread.standard);
                self.right_handed = thread.right_handed;
                self.take(&thread.designation, custom.as_ref(), *starts, params);
            }
            FeatureDef::Hole(hole) => {
                let Some(HoleThread {
                    standard,
                    designation,
                    right_handed,
                    custom,
                    starts,
                    ..
                }) = &hole.thread
                else {
                    return None;
                };
                self.standard = Some(*standard);
                self.right_handed = *right_handed;
                self.take(designation, custom.as_ref(), *starts, params);
            }
            _ => {}
        }
        Some(entry.uid)
    }

    /// The size of a feature: the table's by its designation, or a custom
    /// one's with its basis as the standard.
    fn take(
        &mut self,
        designation: &str,
        custom: Option<&CustomSize>,
        starts: Option<ParamId>,
        params: &Parameters,
    ) {
        if let Some(custom) = custom {
            self.standard = Some(custom.basis.standard());
            let value = |id| param_number(params, id).ok().map(MountValue::Number);
            self.major = value(custom.major);
            self.pitch = value(custom.pitch);
        } else {
            self.designation = Some(MountText::Name(designation.to_owned()));
        }
        if let Some(count) = starts.and_then(|id| param_number(params, id).ok()) {
            self.starts = count.round().max(1.0) as u32;
        }
    }

    /// Its size for the fit; None when it is not known.
    pub fn nominal(&self) -> Option<NominalThread> {
        let own = |v: &Option<MountValue>| v.as_ref().and_then(MountValue::number);
        if let (Some(major), Some(pitch)) = (own(&self.major), own(&self.pitch)) {
            return Some(NominalThread {
                basis: self.standard.unwrap_or_default(),
                major,
                pitch,
                starts: self.starts,
                right_handed: self.right_handed,
            });
        }
        let data = size_named(self.standard, self.designation_name()?).ok()?;
        Some(NominalThread {
            basis: data.family,
            major: data.major,
            pitch: data.pitch,
            // A multi-start size says its own.
            starts: self.starts.max(data.starts),
            right_handed: self.right_handed,
        })
    }
}
