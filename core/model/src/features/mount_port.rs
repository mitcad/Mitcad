// SPDX-License-Identifier: MIT
//! The pipe end of a connection point (mitcad#7161;
//! `reference/linked-designs.md`, "Pipe ends"): a mount frame's `port` says
//! that the frame is at an end of a piping component, how that end is
//! joined, whether it goes into the other end or takes it, its size as the
//! library writes it, the pipe's outside diameter, and by the way of
//! joining how far it goes in, the root gap or the gasket, and a flange's
//! pressure class and bolt circle. What two ends are to each other is in
//! [`crate::pipe_fit`].
//!
//! The frame is at the end of the component with its z out of it: at a
//! pipe's cut end, at the rim of a socket, on a flange's sealing face. A
//! flange's x axis lies midway between two bolt holes, so that the holes of
//! two flanges meet when their axes do.
//!
//! A threaded end says which thread it is in `mount.thread`
//! ([`super::mount_thread`]), which its `port` does not repeat.

use serde::{Deserialize, Serialize};

use super::ValueInput;
use super::joint::{MountKind, MountText, MountValue};
use super::mount_thread::MountThreadSide;
use super::pattern::none;

/// How a pipe end is joined to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortJoint {
    Thread,
    Press,
    ButtWeld,
    SocketWeld,
    Flange,
    Solder,
    Compression,
    PushFit,
    Glue,
    Groove,
}

impl PortJoint {
    pub const ALL: [Self; 10] = [
        Self::Thread,
        Self::Press,
        Self::ButtWeld,
        Self::SocketWeld,
        Self::Flange,
        Self::Solder,
        Self::Compression,
        Self::PushFit,
        Self::Glue,
        Self::Groove,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Thread => "thread",
            Self::Press => "press",
            Self::ButtWeld => "butt_weld",
            Self::SocketWeld => "socket_weld",
            Self::Flange => "flange",
            Self::Solder => "solder",
            Self::Compression => "compression",
            Self::PushFit => "push_fit",
            Self::Glue => "glue",
            Self::Groove => "groove",
        }
    }

    /// Whether one end goes into the other: a butt weld's ends and two
    /// flanges stand against each other.
    pub fn has_sides(self) -> bool {
        !matches!(self, Self::ButtWeld | Self::Flange)
    }

    /// Whether a plain pipe goes into a socket by an insertion depth (a
    /// thread's depth is its thread's own).
    pub fn has_depth(self) -> bool {
        self.has_sides() && self != Self::Thread
    }

    /// Whether the joint is made on a plain pipe end that others of these
    /// take as well: a pipe cut for a press fitting goes into a soldered
    /// one of its diameter.
    pub fn takes_plain_pipe(self) -> bool {
        matches!(
            self,
            Self::Press | Self::Solder | Self::Compression | Self::PushFit
        )
    }
}

/// A connection point's pipe end. Lengths are mm; each value is a number or
/// a text, or a value of the design's parameters ([`MountValue`],
/// [`MountText`]), so that each row of a table has its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountPort<P = ValueInput> {
    pub joint: PortJoint,
    /// `outside` for an end that goes into the other, `inside` for one that
    /// takes it; none for a butt weld and a flange.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<MountThreadSide>,
    /// The size as the library writes it (`DN 25`, `22`, `1`).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub size: Option<MountText<P>>,
    /// The outside diameter of the pipe the end is, or is for. A threaded
    /// end may leave it out: its thread has one.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub diameter: Option<MountValue<P>>,
    /// The wall of a welded end.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub wall: Option<MountValue<P>>,
    /// How far the pipe goes in: a socket's depth from the frame, or the
    /// longest an outside end can go in.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub depth: Option<MountValue<P>>,
    /// What a joint leaves between the ends by default: a butt weld's root
    /// gap, a flange's gasket; on a gasket's own ends its thickness.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub gap: Option<MountValue<P>>,
    /// A flange's pressure class (`PN 16`, `Class 150`).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub class: Option<MountText<P>>,
    /// The standard the end is made to (`EN 1092-1`).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub standard: Option<MountText<P>>,
    /// A flange's bolt circle.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub bolts: Option<PortBolts<P>>,
}

/// A flange's bolt circle about the frame's z, the frame's x midway between
/// two of its holes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortBolts<P = ValueInput> {
    pub count: MountValue<P>,
    /// The bolt circle's diameter.
    pub circle: MountValue<P>,
    /// The holes' diameter.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub hole: Option<MountValue<P>>,
    /// The bolts' thread (`M12`, `1/2-13 UNC`).
    pub size: MountText<P>,
    /// From the sealing face to the face the bolt's head or nut bears on;
    /// none for a gasket.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub thickness: Option<MountValue<P>>,
}

/// The most bolts of a flange.
pub const MAX_FLANGE_BOLTS: u32 = 200;

impl<P> MountPort<P> {
    /// A port of `joint` on `side` and nothing else said.
    pub fn new(joint: PortJoint, side: Option<MountThreadSide>) -> Self {
        Self {
            joint,
            side,
            size: None,
            diameter: None,
            wall: None,
            depth: None,
            gap: None,
            class: None,
            standard: None,
            bolts: None,
        }
    }

    /// The port with its values mapped; `f` gets each one's slot
    /// (`mount.port.diameter`).
    pub(super) fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<MountPort<Q>, E> {
        let mut value = |slot: &str, v: &Option<MountValue<P>>| {
            v.as_ref().map(|v| v.map_param(slot, f)).transpose()
        };
        let diameter = value("mount.port.diameter", &self.diameter)?;
        let wall = value("mount.port.wall", &self.wall)?;
        let depth = value("mount.port.depth", &self.depth)?;
        let gap = value("mount.port.gap", &self.gap)?;
        let mut text = |slot: &str, t: &Option<MountText<P>>| {
            t.as_ref().map(|t| t.map_param(slot, f)).transpose()
        };
        let size = text("mount.port.size", &self.size)?;
        let class = text("mount.port.class", &self.class)?;
        let standard = text("mount.port.standard", &self.standard)?;
        let bolts = match &self.bolts {
            None => None,
            Some(bolts) => Some(PortBolts {
                count: bolts.count.map_param("mount.port.bolts.count", f)?,
                circle: bolts.circle.map_param("mount.port.bolts.circle", f)?,
                hole: bolts
                    .hole
                    .as_ref()
                    .map(|v| v.map_param("mount.port.bolts.hole", f))
                    .transpose()?,
                size: bolts.size.map_param("mount.port.bolts.size", f)?,
                thickness: bolts
                    .thickness
                    .as_ref()
                    .map(|v| v.map_param("mount.port.bolts.thickness", f))
                    .transpose()?,
            }),
        };
        Ok(MountPort {
            joint: self.joint,
            side: self.side,
            size,
            diameter,
            wall,
            depth,
            gap,
            class,
            standard,
            bolts,
        })
    }

    /// The port with its values as numbers and its texts as names, the
    /// parameters' read by `value` and `text`; not checked.
    pub(super) fn values(
        &self,
        value: &mut dyn FnMut(&P) -> Result<f64, String>,
        text: &mut dyn FnMut(&P) -> Result<String, String>,
    ) -> Result<MountPort, String> {
        let mut number = |v: &MountValue<P>| -> Result<MountValue, String> {
            Ok(MountValue::Number(match v {
                MountValue::Number(n) => *n,
                MountValue::Param(p) => value(p)?,
            }))
        };
        let mut optional = |v: &Option<MountValue<P>>| v.as_ref().map(&mut number).transpose();
        let diameter = optional(&self.diameter)?;
        let wall = optional(&self.wall)?;
        let depth = optional(&self.depth)?;
        let gap = optional(&self.gap)?;
        let mut name = |t: &Option<MountText<P>>| t.as_ref().map(|t| t.value(text)).transpose();
        let size = name(&self.size)?;
        let class = name(&self.class)?;
        let standard = name(&self.standard)?;
        let bolts = match &self.bolts {
            None => None,
            Some(bolts) => Some(PortBolts {
                count: number(&bolts.count)?,
                circle: number(&bolts.circle)?,
                hole: bolts.hole.as_ref().map(&mut number).transpose()?,
                size: bolts.size.value(text)?,
                thickness: bolts.thickness.as_ref().map(&mut number).transpose()?,
            }),
        };
        Ok(MountPort {
            joint: self.joint,
            side: self.side,
            size,
            diameter,
            wall,
            depth,
            gap,
            class,
            standard,
            bolts,
        })
    }

    /// Its values.
    fn numbers_of(&self) -> impl Iterator<Item = &MountValue<P>> {
        let bolts = self.bolts.iter().flat_map(|b| {
            [&b.count, &b.circle]
                .into_iter()
                .chain(&b.hole)
                .chain(&b.thickness)
        });
        self.diameter
            .iter()
            .chain(&self.wall)
            .chain(&self.depth)
            .chain(&self.gap)
            .chain(bolts)
    }

    /// Its texts.
    fn texts_of(&self) -> impl Iterator<Item = &MountText<P>> {
        self.size
            .iter()
            .chain(&self.class)
            .chain(&self.standard)
            .chain(self.bolts.iter().map(|b| &b.size))
    }

    /// Its texts, to change: a command's that name a text of the design.
    pub(super) fn texts_mut(&mut self) -> impl Iterator<Item = &mut MountText<P>> {
        self.size
            .iter_mut()
            .chain(&mut self.class)
            .chain(&mut self.standard)
            .chain(self.bolts.iter_mut().map(|b| &mut b.size))
    }

    /// Whether a value of it is a parameter's.
    pub(super) fn has_params(&self) -> bool {
        self.numbers_of().any(|v| matches!(v, MountValue::Param(_)))
            || self
                .texts_of()
                .any(|t| matches!(t, MountText::Param { .. }))
    }

    pub fn size_name(&self) -> Option<&str> {
        self.size.as_ref().and_then(MountText::name)
    }

    pub fn class_name(&self) -> Option<&str> {
        self.class.as_ref().and_then(MountText::name)
    }

    pub fn standard_name(&self) -> Option<&str> {
        self.standard.as_ref().and_then(MountText::name)
    }

    pub fn diameter_mm(&self) -> Option<f64> {
        self.diameter.as_ref().and_then(MountValue::number)
    }

    pub fn wall_mm(&self) -> Option<f64> {
        self.wall.as_ref().and_then(MountValue::number)
    }

    pub fn depth_mm(&self) -> Option<f64> {
        self.depth.as_ref().and_then(MountValue::number)
    }

    pub fn gap_mm(&self) -> Option<f64> {
        self.gap.as_ref().and_then(MountValue::number)
    }

    /// What is wrong with it by itself and on a frame of `kind` whose
    /// thread is on the side `thread`; a parameter's value is checked when
    /// it is evaluated.
    pub(super) fn check(
        &self,
        kind: MountKind,
        thread: Option<MountThreadSide>,
    ) -> Result<(), String> {
        match (self.joint.has_sides(), self.side) {
            (true, None) => {
                return Err(
                    "a pipe end that goes into another or takes one says which: side is outside \
                     or inside"
                        .to_owned(),
                );
            }
            (false, Some(_)) => {
                return Err(
                    "a butt weld's or a flange's end has no side: the two ends stand against each \
                     other"
                        .to_owned(),
                );
            }
            _ => {}
        }
        let fits = match kind {
            MountKind::Face => true,
            MountKind::Shaft => self.side == Some(MountThreadSide::Outside),
            MountKind::Hole => self.side == Some(MountThreadSide::Inside),
            MountKind::Grid | MountKind::Foot => false,
        };
        if !fits {
            return Err(
                "a pipe end is on a face frame, an outside one also on a shaft frame and an inside \
                 one on a hole frame"
                    .to_owned(),
            );
        }
        if self.joint == PortJoint::Thread {
            if thread.is_none() {
                return Err("a threaded pipe end gives its thread in the frame's thread".to_owned());
            }
            if thread != self.side {
                return Err("a threaded pipe end is on the side its thread is on".to_owned());
            }
        } else if thread.is_some() {
            return Err("only a threaded pipe end has a thread".to_owned());
        }
        if self.diameter.is_none() && !matches!(self.joint, PortJoint::Thread | PortJoint::Flange) {
            return Err("a pipe end gives the pipe's outside diameter".to_owned());
        }
        if self.depth.is_some() && !self.joint.has_depth() {
            return Err(
                "only a pipe end that goes into a socket or is one has an insertion depth"
                    .to_owned(),
            );
        }
        if self.depth.is_none()
            && self.joint.has_depth()
            && self.side == Some(MountThreadSide::Inside)
        {
            return Err("a socket gives its insertion depth".to_owned());
        }
        if self.gap.is_some() && self.joint.has_sides() {
            return Err("only a butt weld's or a flange's end has a gap".to_owned());
        }
        match (&self.bolts, self.joint == PortJoint::Flange) {
            (None, true) => return Err("a flange gives its bolts".to_owned()),
            (Some(_), false) => return Err("only a flange has bolts".to_owned()),
            _ => {}
        }
        if self.joint == PortJoint::Flange {
            if self.size.is_none() || self.class.is_none() {
                return Err("a flange gives its size and its pressure class".to_owned());
            }
        } else if self.class.is_some() {
            return Err("only a flange has a pressure class".to_owned());
        }
        let positive = |v: &Option<MountValue<P>>| {
            v.as_ref()
                .and_then(MountValue::number)
                .is_none_or(|v| v.is_finite() && v > 0.0)
        };
        if !(positive(&self.diameter) && positive(&self.wall) && positive(&self.depth)) {
            return Err(
                "a pipe end's outside diameter, wall and insertion depth are lengths above 0"
                    .to_owned(),
            );
        }
        if let (Some(diameter), Some(wall)) = (self.diameter_mm(), self.wall_mm())
            && 2.0 * wall >= diameter
        {
            return Err("a pipe end's wall is less than half its outside diameter".to_owned());
        }
        if self.gap_mm().is_some_and(|g| !(g.is_finite() && g >= 0.0)) {
            return Err("a pipe end's gap is 0 or more".to_owned());
        }
        if self
            .texts_of()
            .filter_map(MountText::name)
            .any(|name| name.trim().is_empty())
        {
            return Err("a pipe end's size, class and standard are not empty".to_owned());
        }
        if let Some(bolts) = &self.bolts {
            if bolts.count.number().is_some_and(|n| {
                !(n.is_finite()
                    && n == n.trunc()
                    && (2.0..=f64::from(MAX_FLANGE_BOLTS)).contains(&n))
            }) {
                return Err(format!(
                    "a flange has a whole number of bolts from 2 to {MAX_FLANGE_BOLTS}"
                ));
            }
            let lengths = [
                Some(&bolts.circle),
                bolts.hole.as_ref(),
                bolts.thickness.as_ref(),
            ];
            if lengths
                .into_iter()
                .flatten()
                .filter_map(MountValue::number)
                .any(|v| !(v.is_finite() && v > 0.0))
            {
                return Err(
                    "a flange's bolt circle, bolt holes and thickness are lengths above 0"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }
}

impl MountPort {
    /// The port with its values as numbers in any form, for a joint origin
    /// of another design.
    pub(super) fn numbers<Q>(&self) -> MountPort<Q> {
        let one = |v: &MountValue| {
            MountValue::Number(match v {
                MountValue::Number(n) | MountValue::Param(ValueInput::Number(n)) => *n,
                MountValue::Param(ValueInput::Name(_)) => f64::NAN,
            })
        };
        let name = |t: &MountText| MountText::Name(t.name().unwrap_or_default().to_owned());
        MountPort {
            joint: self.joint,
            side: self.side,
            size: self.size.as_ref().map(name),
            diameter: self.diameter.as_ref().map(one),
            wall: self.wall.as_ref().map(one),
            depth: self.depth.as_ref().map(one),
            gap: self.gap.as_ref().map(one),
            class: self.class.as_ref().map(name),
            standard: self.standard.as_ref().map(name),
            bolts: self.bolts.as_ref().map(|b| PortBolts {
                count: one(&b.count),
                circle: one(&b.circle),
                hole: b.hole.as_ref().map(one),
                size: name(&b.size),
                thickness: b.thickness.as_ref().map(one),
            }),
        }
    }
}

impl PortBolts {
    /// How many there are, once evaluated.
    pub fn count_number(&self) -> Option<u32> {
        let count = self.count.number()?;
        (count >= 1.0 && count <= f64::from(MAX_FLANGE_BOLTS)).then_some(count.round() as u32)
    }

    pub fn circle_mm(&self) -> Option<f64> {
        self.circle.number()
    }

    pub fn hole_mm(&self) -> Option<f64> {
        self.hole.as_ref().and_then(MountValue::number)
    }

    pub fn thickness_mm(&self) -> Option<f64> {
        self.thickness.as_ref().and_then(MountValue::number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::joint::MountSpec;
    use serde_json::{Value, json};

    fn checked(spec: Value) -> Result<MountSpec, String> {
        let spec: MountSpec = serde_json::from_value(spec).map_err(|e| e.to_string())?;
        spec.check().map(|()| spec)
    }

    fn flange() -> Value {
        json!({"name": "end", "port": {"joint": "flange", "size": "DN 50", "class": "PN 16",
            "standard": "EN 1092-1", "gap": 2,
            "bolts": {"count": 4, "circle": 125, "hole": 18, "size": "M16", "thickness": 18}}})
    }

    #[test]
    fn a_pipe_end_is_read_and_written_as_it_was_given() {
        for spec in [
            flange(),
            json!({"name": "a", "kind": "shaft", "port": {"joint": "press", "side": "outside",
                   "size": "22", "diameter": 22.0}}),
            json!({"name": "b", "kind": "hole", "port": {"joint": "press", "side": "inside",
                   "size": "22", "diameter": 22.0, "depth": 21.0}}),
            json!({"name": "c", "kind": "face", "port": {"joint": "butt_weld", "size": "DN 25",
                   "diameter": 33.7, "wall": 2.6, "gap": 2.0}}),
        ] {
            let read = checked(spec.clone()).unwrap_or_else(|e| panic!("{spec}: {e}"));
            let written = serde_json::to_value(&read).unwrap();
            assert_eq!(serde_json::from_value::<MountSpec>(written).unwrap(), read);
            // Given to a joint origin of another design it is the same.
            assert_eq!(read.numbers::<ValueInput>(), read);
        }
        let own = checked(flange()).unwrap().port.unwrap();
        let bolts = own.bolts.unwrap();
        assert_eq!(bolts.count_number(), Some(4));
        assert_eq!(bolts.circle_mm(), Some(125.0));
    }

    #[test]
    fn a_wrong_pipe_end_is_refused_in_words() {
        let port = |kind: &str, port: Value| json!({"name": "end", "kind": kind, "port": port});
        let mut no_bolts = flange();
        no_bolts["port"].as_object_mut().unwrap().remove("bolts");
        let mut one_bolt = flange();
        one_bolt["port"]["bolts"]["count"] = json!(1);
        for (spec, wanted) in [
            (
                port("shaft", json!({"joint": "press", "diameter": 22})),
                "says which: side is outside or inside",
            ),
            (
                port(
                    "hole",
                    json!({"joint": "press", "side": "outside", "diameter": 22}),
                ),
                "an inside one on a hole frame",
            ),
            (
                port(
                    "hole",
                    json!({"joint": "press", "side": "inside", "diameter": 22}),
                ),
                "a socket gives its insertion depth",
            ),
            (
                port(
                    "face",
                    json!({"joint": "butt_weld", "side": "outside", "diameter": 22}),
                ),
                "has no side",
            ),
            (
                port("face", json!({"joint": "butt_weld"})),
                "gives the pipe's outside diameter",
            ),
            (
                port(
                    "face",
                    json!({"joint": "butt_weld", "diameter": 20, "wall": 10}),
                ),
                "less than half its outside diameter",
            ),
            (
                port("shaft", json!({"joint": "thread", "side": "outside"})),
                "gives its thread in the frame's thread",
            ),
            (no_bolts, "a flange gives its bolts"),
            (one_bolt, "a whole number of bolts"),
            (
                port(
                    "face",
                    json!({"joint": "butt_weld", "diameter": 22, "class": "PN 16"}),
                ),
                "only a flange has a pressure class",
            ),
        ] {
            let error = checked(spec.clone()).expect_err("refused");
            assert!(error.contains(wanted), "{spec}: {error}");
        }
        let unknown = port("face", json!({"joint": "riveted", "diameter": 22}));
        assert!(checked(unknown).is_err());
    }
}
