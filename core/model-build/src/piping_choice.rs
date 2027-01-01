// SPDX-License-Identifier: MIT
//! Choosing a piping component (mitcad#7161; `reference/build.md`,
//! "Piping"): the material, the way of joining, the shape, the other end
//! and the size narrow the components of the libraries in that order, by the
//! end that was clicked. A choice that is no longer possible goes to the
//! nearest possible one, but a component chosen by hand that does not go to
//! the end stays, with the reason (mitcad#7645); what the panel then shows,
//! what is possible and why nothing is left are worked out here, from the
//! libraries' lists alone: no design is read.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use mitcad_model::features::NominalThread;
use mitcad_model::pipe_fit::{
    FitNote, Misfit, PipeEnd, SAME_WALL, drilled_for, fit, fits_hole, fits_outside, nominal_bore,
    round_fit, same_diameter, same_name,
};
use mitcad_model::piping_parts::{
    DesignEnd, PipeCut, PipeShape, PipingPart, PipingSize, material_order,
};
use mitcad_model::{MountSpec, MountThreadSide, PortJoint};
use serde::{Deserialize, Serialize};

/// A tile of the panel's Joint: a way of joining as a person names it. A
/// butt weld and a socket weld are both welded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelJoint {
    Threaded,
    Press,
    Welded,
    Flanged,
    Soldered,
    Compression,
    PushFit,
    Glued,
    Grooved,
}

impl PanelJoint {
    /// The tiles in the panel's order.
    pub const ALL: [Self; 9] = [
        Self::Threaded,
        Self::Press,
        Self::Welded,
        Self::Flanged,
        Self::Soldered,
        Self::Compression,
        Self::PushFit,
        Self::Glued,
        Self::Grooved,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Threaded => "threaded",
            Self::Press => "press",
            Self::Welded => "welded",
            Self::Flanged => "flanged",
            Self::Soldered => "soldered",
            Self::Compression => "compression",
            Self::PushFit => "push_fit",
            Self::Glued => "glued",
            Self::Grooved => "grooved",
        }
    }

    pub fn of(joint: PortJoint) -> Self {
        match joint {
            PortJoint::Thread => Self::Threaded,
            PortJoint::Press => Self::Press,
            PortJoint::ButtWeld | PortJoint::SocketWeld => Self::Welded,
            PortJoint::Flange => Self::Flanged,
            PortJoint::Solder => Self::Soldered,
            PortJoint::Compression => Self::Compression,
            PortJoint::PushFit => Self::PushFit,
            PortJoint::Glue => Self::Glued,
            PortJoint::Groove => Self::Grooved,
        }
    }

    /// Whether its tile is there before a library has components of it.
    pub fn always_shown(self) -> bool {
        matches!(
            self,
            Self::Threaded | Self::Press | Self::Welded | Self::Flanged
        )
    }
}

/// Which component a choice names.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentKey {
    pub library: String,
    pub component: String,
}

/// A field of the panel that a person can choose by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChoiceField {
    Material,
    Joint,
    Shape,
    OtherEnd,
    Size,
    Component,
    ConnectedEnd,
    /// The component's own options, all of them.
    Options,
}

/// What the panel has chosen. A field left out takes the first possible
/// value; one in `by_hand` stays when an end is clicked.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PipingChoice {
    pub material: Option<String>,
    pub joint: Option<PanelJoint>,
    pub shape: Option<PipeShape>,
    pub other_end: Option<MountThreadSide>,
    /// The size at the connected end, as the library writes it.
    pub size: Option<String>,
    pub component: Option<ComponentKey>,
    pub supplier: Option<String>,
    pub standard: Option<String>,
    /// The component's other options by their names (a wall, a pressure
    /// class, a reducer's second size), as texts; in what the choices come
    /// to ([`Chosen::choice`]) those that were given and stay.
    pub options: BTreeMap<String, String>,
    /// The end that is joined, by its name; it goes with `component`.
    pub connected_end: Option<String>,
    pub by_hand: BTreeSet<ChoiceField>,
}

/// What a component is to be joined to.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// The end of a placed piping component, and that component's material
    /// where it is known.
    End {
        end: Box<PipeEnd>,
        material: Option<String>,
    },
    /// A hole or a round end of an ordinary body.
    Round {
        side: MountThreadSide,
        diameter: Option<f64>,
        thread: Option<NominalThread>,
    },
    /// A flat face, which takes any component.
    Flat,
}

impl Target {
    pub fn end(&self) -> Option<&PipeEnd> {
        match self {
            Self::End { end, .. } => Some(end),
            _ => None,
        }
    }

    fn material(&self) -> Option<&String> {
        match self {
            Self::End { material, .. } => material.as_ref(),
            _ => None,
        }
    }

    /// The way of joining it asks for.
    fn joint(&self) -> Option<PanelJoint> {
        match self {
            Self::End { end, .. } => Some(PanelJoint::of(end.joint())),
            Self::Round { thread, .. } => thread.as_ref().map(|_| PanelJoint::Threaded),
            Self::Flat => None,
        }
    }

    /// Whether an end goes there, and how far its size is from the target's.
    pub fn takes(&self, own: &PipeEnd) -> Result<f64, Misfit> {
        match self {
            Self::End { end, .. } => fit(own, end).map(|_| 0.0),
            Self::Round {
                side,
                diameter,
                thread,
            } => round_fit(own, *side, *diameter, thread.as_ref()),
            Self::Flat => Ok(0.0),
        }
    }

    /// The wall that a component welded to it takes.
    fn wall(&self) -> Option<f64> {
        self.end()
            .filter(|end| end.joint() == PortJoint::ButtWeld)
            .and_then(|end| end.port.wall_mm())
    }

    fn diameter(&self) -> Option<f64> {
        match self {
            Self::End { end, .. } => end.diameter(),
            Self::Round { diameter, .. } => *diameter,
            Self::Flat => None,
        }
    }
}

/// Which side of a round end of an ordinary body the components of the
/// libraries are for, `Some(true)` its hole; None where nothing is made for
/// either. The end of a pipe drawn as a body is a thin ring: a click on its
/// bore or on the ring means the pipe, as one on its outside does, and only a
/// hole that is threaded, or drilled for a thread, is meant itself.
pub fn side_meant(
    parts: &[&PipingPart],
    hole: &Target,
    outside: &Target,
    hole_first: bool,
) -> Option<bool> {
    let threaded = |t: &Target| {
        matches!(
            t,
            Target::Round {
                thread: Some(_),
                ..
            }
        )
    };
    match (threaded(hole), threaded(outside)) {
        (true, true) => return Some(hole_first),
        (true, false) => return Some(true),
        (false, true) => return Some(false),
        (false, false) => {}
    }
    let (bore, outer) = (hole.diameter()?, outside.diameter()?);
    let any = |fits: &dyn Fn(&PipeEnd) -> bool| {
        parts
            .iter()
            .flat_map(|part| &part.sizes)
            .filter(|size| size.shape != PipeShape::Gasket)
            .flat_map(|size| &size.ends)
            .filter_map(|end| PipeEnd::of(&end.0))
            .any(|own| fits(&own))
    };
    if any(&|own| drilled_for(own, bore, outer)) {
        Some(true)
    } else if any(&|own| fits_outside(own, outer)) {
        Some(false)
    } else {
        any(&|own| fits_hole(own, bore)).then_some(true)
    }
}

/// A tile: whether it can be chosen with the choices before it, and goes to
/// the clicked end where anything of them does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile<T> {
    pub value: T,
    pub possible: bool,
}

/// An option of the component that is still open, with the values the sizes
/// left have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOption {
    pub name: String,
    pub values: Vec<String>,
    pub value: String,
}

/// The choice that leaves no component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoneLeft {
    /// There is no piping component on the computer.
    Libraries,
    /// Nothing chosen fits the clicked end; why the nearest does not.
    End(Misfit),
    /// The component asked for does not fit the clicked end.
    Component(Misfit),
    /// The component asked for is not there.
    Gone,
    Material,
    Size,
    Filter,
}

impl NoneLeft {
    pub fn text(self) -> &'static str {
        match self {
            Self::Libraries => "No library on this computer has piping components.",
            Self::Component(Misfit::Joint) => {
                "The chosen component is not joined the way this end is. Choose another component."
            }
            Self::End(why) | Self::Component(why) => why.text(),
            Self::Gone => {
                "The chosen component is not among the piping components on this computer. Choose \
                 another component."
            }
            Self::Material => {
                "No component of this material fits the end. Choose another material."
            }
            Self::Size => "No component of these choices has this size. Choose another size.",
            Self::Filter => {
                "No component is left with this supplier and standard. Choose another of them."
            }
        }
    }
}

/// The component the choices come to, in its size, with the end that is
/// connected.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub library: String,
    pub url: String,
    pub rev: String,
    /// Who gets the library: `everyone`, `pro`, `enterprise` or empty.
    pub access: String,
    pub component: String,
    pub name: String,
    pub length: Option<PipeCut>,
    pub size: PipingSize,
    /// Its connected end, a place in the size's ends.
    pub end: usize,
    /// The version MitCad Cloud offers of its library, which is not on this
    /// computer.
    pub offered: Option<String>,
    /// It has a cosmetic thread, which Modeled Threads builds modeled.
    pub threads: bool,
}

impl Picked {
    pub fn key(&self) -> ComponentKey {
        ComponentKey {
            library: self.library.clone(),
            component: self.component.clone(),
        }
    }

    pub fn end_name(&self) -> &str {
        self.size.ends[self.end].name()
    }

    /// The connected end's data. (A size's ends all have a port.)
    pub fn pipe_end(&self) -> Option<PipeEnd> {
        self.size.ends[self.end].end()
    }
}

/// A component in one of its sizes with the end that would be connected.
#[derive(Debug, Clone, Copy)]
struct Candidate<'a> {
    part: &'a PipingPart,
    size: &'a PipingSize,
    end: usize,
}

impl Candidate<'_> {
    fn picked(&self) -> Picked {
        Picked {
            library: self.part.library.clone(),
            url: self.part.url.clone(),
            rev: self.part.rev.clone(),
            access: self.part.access.clone(),
            component: self.part.component.clone(),
            name: self.part.name.clone(),
            length: self.part.length.clone(),
            size: self.size.clone(),
            end: self.end,
            offered: self.part.offered.clone(),
            threads: self.part.offers_threads(self.size),
        }
    }

    fn key(&self) -> ComponentKey {
        ComponentKey {
            library: self.part.library.clone(),
            component: self.part.component.clone(),
        }
    }

    fn end_name(&self) -> &str {
        self.size.ends[self.end].name()
    }

    fn pipe_end(&self) -> Option<PipeEnd> {
        self.size.ends[self.end].end()
    }

    fn joint(&self) -> Option<PanelJoint> {
        let port = self.size.ends[self.end].0.port.as_ref()?;
        Some(PanelJoint::of(port.joint))
    }

    /// Whether another end than its connected one is joined with `joint`.
    fn goes_on_with(&self, joint: PanelJoint) -> bool {
        let others = self.size.ends.iter().enumerate();
        others.filter(|(at, _)| *at != self.end).any(|(_, end)| {
            let port = end.0.port.as_ref();
            port.is_some_and(|port| PanelJoint::of(port.joint) == joint)
        })
    }

    /// Whether it is among the components of a shape: its own, and a
    /// threaded reducer also where one looks for it by its ends, a reducing
    /// nipple among the nipples (outside threads all round) and a reducing
    /// socket among the couplings (inside ones).
    fn is_of(&self, shape: PipeShape) -> bool {
        let side = match shape {
            PipeShape::Nipple => MountThreadSide::Outside,
            PipeShape::Coupling => MountThreadSide::Inside,
            _ => return self.size.shape == shape,
        };
        let threaded = |end: &DesignEnd| {
            let port = end.0.port.as_ref();
            port.is_some_and(|p| p.joint == PortJoint::Thread && p.side == Some(side))
        };
        self.size.shape == shape
            || (self.size.shape == PipeShape::Reducer && self.size.ends.iter().all(threaded))
    }

    /// Whether its connected end is a plain pipe's, which goes into the
    /// sockets of other joints too.
    fn is_plain_pipe(&self) -> bool {
        let port = self.size.ends[self.end].0.port.as_ref();
        port.is_some_and(|p| p.joint.takes_plain_pipe() && p.side == Some(MountThreadSide::Outside))
    }

    /// The side of its first other end that has one.
    fn other_side(&self) -> Option<MountThreadSide> {
        self.size
            .ends
            .iter()
            .enumerate()
            .filter(|(at, _)| *at != self.end)
            .find_map(|(_, end)| end.0.port.as_ref()?.side)
    }

    fn size_name(&self) -> String {
        size_name_of(&self.size.ends[self.end].0)
    }

    fn diameter(&self) -> f64 {
        self.pipe_end()
            .and_then(|end| end.diameter())
            .unwrap_or(f64::MAX)
    }

    fn option(&self, name: &str) -> Option<&String> {
        self.size.options.get(name)
    }

    /// Whether its connected end is joined as `joint`; a plain pipe is a
    /// pipe of every joint that takes one.
    fn goes_by(&self, joint: PanelJoint) -> bool {
        self.joint() == Some(joint) || (takes_plain(joint) && self.is_plain_pipe())
    }

    /// Whether it is as `given` has the field; a field left out, and a side
    /// that its other ends do not have, say nothing against it.
    fn agrees(&self, field: ChoiceField, given: &PipingChoice) -> bool {
        match field {
            ChoiceField::Material => given
                .material
                .as_ref()
                .is_none_or(|m| m.eq_ignore_ascii_case(&self.size.material)),
            ChoiceField::Joint => given.joint.is_none_or(|joint| self.goes_by(joint)),
            ChoiceField::Shape => given.shape.is_none_or(|shape| self.is_of(shape)),
            ChoiceField::OtherEnd => match (given.other_end, self.other_side()) {
                (Some(wanted), Some(side)) => wanted == side,
                _ => true,
            },
            ChoiceField::Size => given
                .size
                .as_ref()
                .is_none_or(|size| same_name(&self.size_name(), size)),
            ChoiceField::Component | ChoiceField::ConnectedEnd | ChoiceField::Options => true,
        }
    }

    /// The wall of its connected end where that is welded end to end.
    fn wall(&self) -> Option<f64> {
        let port = self.size.ends[self.end].0.port.as_ref();
        port.filter(|port| port.joint == PortJoint::ButtWeld)
            .and_then(|port| port.wall_mm())
    }

    /// Whether its connected end is welded with the wall `wall`.
    fn has_wall(&self, wall: f64) -> bool {
        self.wall()
            .is_some_and(|own| (own - wall).abs() <= SAME_WALL)
    }

    /// How far the bores (DN) of the ends that are joined in another way
    /// than its connected one are from that one's, 0 for the same: a 1 in
    /// thread's pipe is the 28 mm one, both DN 25. 0 also where no end is
    /// joined in another way or a size names no DN.
    fn bore_apart(&self) -> u32 {
        let bore = |end: usize| {
            let port = self.size.ends[end].0.port.as_ref()?;
            Some((PanelJoint::of(port.joint), nominal_bore(port.size_name()?)?))
        };
        let Some((joint, own)) = bore(self.end) else {
            return 0;
        };
        (0..self.size.ends.len())
            .filter_map(bore)
            .filter(|(other, _)| *other != joint)
            .map(|(_, dn)| ((dn / own).ln().abs() * 1000.0).round() as u32)
            .max()
            .unwrap_or(0)
    }

    /// Whether the option `name` is how deep one of its ends is.
    fn is_depth(&self, name: &str) -> bool {
        let value = self.option(name).and_then(|text| text.parse::<f64>().ok());
        value.is_some_and(|value| {
            self.size.ends.iter().any(|end| {
                let depth = end.0.port.as_ref().and_then(|port| port.depth_mm());
                depth.is_some_and(|depth| {
                    [1.0, 25.4]
                        .iter()
                        .any(|unit| (value * unit - depth).abs() < 1e-3)
                })
            })
        })
    }
}

/// Whether a plain pipe goes into the sockets of a joint.
fn takes_plain(joint: PanelJoint) -> bool {
    PortJoint::ALL
        .into_iter()
        .any(|p| p.takes_plain_pipe() && PanelJoint::of(p) == joint)
}

/// Why none of a list goes to the target: a matching pipe's reason before
/// another size's.
fn why_not(list: &[Candidate<'_>], target: &Target) -> Option<Misfit> {
    let mut reasons: Vec<(bool, Misfit)> = list
        .iter()
        .filter_map(Candidate::pipe_end)
        .filter_map(|own| {
            let near = matches!((own.diameter(), target.diameter()),
                (Some(a), Some(b)) if same_diameter(a, b));
            Some((!near, target.takes(&own).err()?))
        })
        .collect();
    reasons.sort_by_key(|(far, _)| *far);
    reasons.first().map(|(_, why)| *why)
}

/// The component the choices name (mitcad#7645).
struct Asked<'a> {
    /// Its sizes and ends that the other choices leave, those that go to the
    /// target where there are some; none when the others lead to another
    /// component.
    able: Vec<Candidate<'a>>,
    /// Why it cannot be placed: it goes to no such end, or one by hand is
    /// not there.
    refused: Option<NoneLeft>,
    /// Whether it goes to the target when the choices by hand are left out
    /// (another size of it does).
    fits_otherwise: bool,
}

impl<'a> Asked<'a> {
    fn of(
        all: &[Candidate<'a>],
        given: &PipingChoice,
        target: Option<&Target>,
        fits: impl Fn(&Candidate<'a>) -> bool,
    ) -> Self {
        const NARROWING: [ChoiceField; 5] = [
            ChoiceField::Material,
            ChoiceField::Joint,
            ChoiceField::Shape,
            ChoiceField::OtherEnd,
            ChoiceField::Size,
        ];
        let mut asked = Self {
            able: Vec::new(),
            refused: None,
            fits_otherwise: false,
        };
        let Some(key) = &given.component else {
            return asked;
        };
        let own: Vec<Candidate<'a>> = all.iter().filter(|c| c.key() == *key).copied().collect();
        if own.is_empty() {
            let by_hand = given.by_hand.contains(&ChoiceField::Component);
            asked.refused = by_hand.then_some(NoneLeft::Gone);
            return asked;
        }
        // A supplier or a standard is a filter wherever something has it.
        let filtered = |c: &Candidate<'a>| {
            let kept = |wanted: &Option<String>, names: fn(&PipingSize) -> &Vec<String>| {
                wanted.as_ref().is_none_or(|name| {
                    has_name(names(c.size), name)
                        || !all.iter().any(|o| has_name(names(o.size), name))
                })
            };
            kept(&given.supplier, |s| &s.suppliers) && kept(&given.standard, |s| &s.standards)
        };
        let by_hand = |field: &ChoiceField| given.by_hand.contains(field);
        let agrees = |c: &Candidate<'a>, but: Option<ChoiceField>| {
            NARROWING
                .iter()
                .filter(|field| Some(**field) != but && by_hand(field))
                .all(|field| c.agrees(*field, given))
        };
        let left: Vec<Candidate<'a>> = own
            .iter()
            .filter(|c| filtered(c) && agrees(c, None))
            .copied()
            .collect();
        // By hand it is before the choices that are not; else what is given
        // beside it narrows first. (The size follows the end that is picked.)
        let elsewhere = !by_hand(&ChoiceField::Component)
            && NARROWING
                .iter()
                .filter(|field| **field != ChoiceField::Size)
                .any(|field| !own.iter().any(|c| c.agrees(*field, given)));
        if left.is_empty() || elsewhere {
            return asked;
        }
        // (The other end's side is only a choice where both are there.)
        for but in [None, Some(ChoiceField::OtherEnd)] {
            asked.able = own
                .iter()
                .filter(|c| filtered(c) && agrees(c, but) && fits(c))
                .copied()
                .collect();
            if !asked.able.is_empty() {
                return asked;
            }
        }
        // The reason of an end that is joined as the picked one is, before
        // those of its other ends.
        if let Some(target) = target {
            let joined: Vec<Candidate<'a>> = left
                .iter()
                .filter(|c| {
                    c.pipe_end()
                        .is_some_and(|own| target.takes(&own) != Err(Misfit::Joint))
                })
                .copied()
                .collect();
            let why = why_not(&joined, target).or_else(|| why_not(&left, target));
            asked.refused = why.map(NoneLeft::Component);
            asked.fits_otherwise = own.iter().any(fits);
        }
        asked.able = left;
        asked
    }

    /// Keeps of it what a choice leaves, all where the choice leaves
    /// nothing.
    fn narrow(&mut self, keep: impl Fn(&Candidate<'a>) -> bool) {
        if self.able.iter().any(&keep) {
            self.able.retain(keep);
        }
    }
}

/// A list without those that are welded with another wall than the end they
/// go to; all of them where there is no such wall or none has it.
fn of_wall<'a>(list: &[Candidate<'a>], wall: Option<f64>) -> Vec<Candidate<'a>> {
    match wall.filter(|wall| list.iter().any(|c| c.has_wall(*wall))) {
        Some(wall) => list
            .iter()
            .filter(|c| c.wall().is_none() || c.has_wall(wall))
            .copied()
            .collect(),
        None => list.to_vec(),
    }
}

/// A list with only those whose other ends' bores are nearest to the
/// connected one's.
fn of_bore(mut list: Vec<Candidate<'_>>) -> Vec<Candidate<'_>> {
    let nearest = list.iter().map(Candidate::bore_apart).min();
    list.retain(|c| Some(c.bore_apart()) == nearest);
    list
}

/// The one of a list that is nearest to the choices: with the most of the
/// options given, then with the wall of the end it is welded to, then with
/// one bore in ends joined in different ways, then the first.
fn best<'c, 'a>(
    list: &'c [Candidate<'a>],
    given: &BTreeMap<String, String>,
    wall: Option<f64>,
) -> Option<&'c Candidate<'a>> {
    list.iter().min_by_key(|c| {
        let matched = given
            .iter()
            .filter(|(name, value)| c.option(name) == Some(*value))
            .count();
        let walled = wall.is_some_and(|wall| c.has_wall(wall));
        (Reverse(matched), !walled, c.bore_apart())
    })
}

/// Whether the value of the option `name` follows from those of `others` in
/// a component's sizes.
fn follows(name: &str, others: &[&str], list: &[Candidate<'_>]) -> bool {
    let mut known: BTreeMap<Vec<Option<&String>>, Option<&String>> = BTreeMap::new();
    list.iter().all(|c| {
        let of = others.iter().map(|other| c.option(other)).collect();
        let value = c.option(name);
        *known.entry(of).or_insert(value) == value
    })
}

/// The options that decide between the sizes of a component, in the order
/// of its table: those whose value follows from the others are left out,
/// how deep an end is before anything else.
fn deciding<'a>(list: &[Candidate<'a>]) -> Vec<&'a str> {
    let names: BTreeSet<&'a str> = list
        .iter()
        .flat_map(|c| c.size.options.keys())
        .map(String::as_str)
        .collect();
    let mut names: Vec<&'a str> = names.into_iter().collect();
    let order: &[String] = list.first().map_or(&[], |c| c.part.order.as_slice());
    names.sort_by_key(|name| {
        let place = order.iter().position(|other| other == name);
        (
            list.iter().all(|c| c.is_depth(name)),
            place.unwrap_or(order.len()),
        )
    });
    for at in (0..names.len()).rev() {
        let mut others = names.clone();
        let name = others.remove(at);
        if follows(name, &others, list) {
            names = others;
        }
    }
    names
}

/// An end's size, as the library writes it, else its thread's.
pub fn size_name_of(spec: &MountSpec) -> String {
    let port = spec.port.as_ref().and_then(|p| p.size_name());
    let thread = spec.thread.as_ref().and_then(|t| t.designation_name());
    port.or(thread).unwrap_or_default().to_owned()
}

/// What the choices come to.
#[derive(Debug, Clone)]
pub struct Chosen {
    pub materials: Vec<String>,
    pub joints: Vec<Tile<PanelJoint>>,
    pub shapes: Vec<Tile<PipeShape>>,
    /// Both sides where the choice is asked, else empty.
    pub other_ends: Vec<MountThreadSide>,
    pub sizes: Vec<String>,
    /// The components that still fit, each once; before them one by hand that
    /// does not.
    pub components: Vec<(ComponentKey, String)>,
    pub suppliers: Vec<String>,
    pub standards: Vec<String>,
    pub options: Vec<OpenOption>,
    /// The ends of the component that can be the connected one.
    pub connected_ends: Vec<String>,
    /// The choices as they are now.
    pub choice: PipingChoice,
    /// The fields whose choice was no longer possible and went elsewhere.
    pub moved: Vec<ChoiceField>,
    pub picked: Option<Picked>,
    /// What is told of the two ends (walls that differ).
    pub notes: Vec<FitNote>,
    pub problem: Option<NoneLeft>,
    /// Why the component asked for cannot be placed, also when it was not by
    /// hand and another one took its place in the panel.
    pub refused: Option<NoneLeft>,
    /// That the other choices led to another component than the one asked
    /// for, or that this one is not there, in words with the names. (One that
    /// gives way to the pipe's wall is not told.)
    pub replaced: Option<String>,
    /// Why the joint chosen by hand or the shape given does not go to the
    /// clicked end, where another took its place: the panel shows the other
    /// one, a command that asked for the first is refused.
    pub unfit: Option<Misfit>,
}

/// The nearest possible of `all` to `wanted`: itself, else the closest in
/// the panel's order, the one after it before the one before.
fn nearest<T: Copy + PartialEq>(
    all: &[T],
    wanted: Option<T>,
    possible: impl Fn(T) -> bool,
) -> Option<T> {
    let at = wanted.and_then(|w| all.iter().position(|v| *v == w));
    let from = at.unwrap_or(0);
    let mut places: Vec<usize> = (0..all.len()).filter(|i| possible(all[*i])).collect();
    places.sort_by_key(|i| (i.abs_diff(from), *i < from));
    places.first().map(|i| all[*i])
}

/// Names in the order they come, each once without regard to case.
fn each_once<'a>(names: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(name)) {
            out.push(name.clone());
        }
    }
    out
}

fn has_name(names: &[String], wanted: &str) -> bool {
    names
        .iter()
        .any(|n| n.trim().eq_ignore_ascii_case(wanted.trim()))
}

/// Works out what the choices `given` come to among `parts`, joined to
/// `target` when an end was clicked.
pub fn choose(parts: &[&PipingPart], given: &PipingChoice, target: Option<&Target>) -> Chosen {
    choose_among(parts, given, target, false)
}

/// [`choose`] for a component that is there: what it is stays as it is,
/// also where its wall is not that of the end it is welded to.
pub fn choose_for_edit(
    parts: &[&PipingPart],
    given: &PipingChoice,
    target: Option<&Target>,
) -> Chosen {
    choose_among(parts, given, target, true)
}

fn choose_among<'a>(
    parts: &[&'a PipingPart],
    given: &PipingChoice,
    target: Option<&Target>,
    edit: bool,
) -> Chosen {
    let all: Vec<Candidate<'a>> = parts
        .iter()
        .flat_map(|part| part.sizes.iter().map(move |size| (*part, size)))
        .filter(|(_, size)| size.shape != PipeShape::Gasket)
        .flat_map(|(part, size)| (0..size.ends.len()).map(move |end| Candidate { part, size, end }))
        .collect();
    let by_hand = |field| given.by_hand.contains(&field);
    let mut choice = given.clone();
    let mut moved = Vec::new();

    // What goes to the clicked end; nothing of the choices may, and the
    // panel then says why.
    let fits = |c: &Candidate<'a>| match (target, c.pipe_end()) {
        (Some(t), Some(own)) => t.takes(&own).is_ok(),
        (None, Some(_)) => true,
        (_, None) => false,
    };

    // The component asked for leads the choices that are not by hand: all of
    // them when it is by hand itself, else those left out.
    let mut asked = Asked::of(&all, given, target, fits);
    let component_by_hand = by_hand(ChoiceField::Component);
    let stays = component_by_hand && asked.refused.is_some();
    let led = !asked.able.is_empty();
    let leads = |field, given: bool| led && !by_hand(field) && (component_by_hand || !given);

    // The material: by hand, else the clicked end's, else the last one.
    let mut materials = each_once(all.iter().map(|c| &c.size.material));
    materials.sort_by_key(|name| material_order(name));
    let from_end = target.and_then(Target::material).cloned();
    let wanted = if by_hand(ChoiceField::Material) {
        given.material.clone()
    } else if leads(ChoiceField::Material, given.material.is_some()) {
        let of_it = |name: &String| {
            let mut own = asked.able.iter();
            own.any(|c| c.size.material.eq_ignore_ascii_case(name))
        };
        from_end
            .filter(of_it)
            .or_else(|| given.material.clone().filter(of_it))
            .or_else(|| asked.able.first().map(|c| c.size.material.clone()))
    } else {
        from_end.or_else(|| given.material.clone())
    };
    choice.material = wanted
        .as_ref()
        .and_then(|w| materials.iter().find(|m| m.eq_ignore_ascii_case(w)))
        .or(materials.first())
        .cloned();
    if given.material.is_some() && choice.material != given.material {
        moved.push(ChoiceField::Material);
    }
    asked.narrow(|c| c.agrees(ChoiceField::Material, &choice));
    let of_material: Vec<Candidate<'a>> = all
        .iter()
        .filter(|c| {
            choice
                .material
                .as_ref()
                .is_some_and(|m| m.eq_ignore_ascii_case(&c.size.material))
        })
        .copied()
        .collect();

    // Where nothing of the choices so far goes to the clicked end, they are
    // offered as without an end, and the panel says why.
    let to_offer = |list: &[Candidate<'a>]| {
        let fitting: Vec<Candidate<'a>> = list.iter().filter(|c| fits(c)).copied().collect();
        if fitting.is_empty() {
            list.to_vec()
        } else {
            fitting
        }
    };

    // The joint: the connected end's, or, at an end that is joined in
    // another way, one that the component goes on with (from a thread to
    // press). A plain pipe is a pipe of every joint that takes one. A tile
    // the program does not always show comes with the first component of it,
    // whatever its material.
    let from_end = target.and_then(Target::joint);
    let made_with = |c: &Candidate<'a>, joint: PanelJoint| {
        c.joint() == Some(joint)
            || (from_end.is_some_and(|end| end != joint) && c.goes_on_with(joint))
    };
    let of_the_joint =
        |c: &Candidate<'a>, joint: PanelJoint| made_with(c, joint) || c.goes_by(joint);
    let joint_there = |list: &[Candidate<'a>], joint| list.iter().any(|c| c.joint() == Some(joint));
    let offered = to_offer(&of_material);
    // What is there already stays as it is while it is edited.
    let kept = |there: bool| edit && there;
    let joints: Vec<Tile<PanelJoint>> = PanelJoint::ALL
        .into_iter()
        .filter(|joint| joint.always_shown() || joint_there(&all, *joint))
        .map(|value| Tile {
            value,
            possible: offered.iter().any(|c| made_with(c, value))
                || kept(given.joint == Some(value) && joint_there(&of_material, value)),
        })
        .collect();
    let wanted = if by_hand(ChoiceField::Joint) {
        given.joint
    } else if asked.refused.is_none() && leads(ChoiceField::Joint, given.joint.is_some()) {
        let of_it = |joint: &PanelJoint| asked.able.iter().any(|c| c.goes_by(*joint));
        from_end
            .filter(of_it)
            .or_else(|| given.joint.filter(of_it))
            .or_else(|| asked.able.first()?.joint())
    } else {
        from_end.or(given.joint)
    };
    choice.joint = nearest(&PanelJoint::ALL, wanted, |j| {
        joints.iter().any(|t| t.value == j && t.possible)
    });
    if given.joint.is_some() && choice.joint != given.joint {
        moved.push(ChoiceField::Joint);
    }
    let mut unfit = None;
    if by_hand(ChoiceField::Joint) && choice.joint != given.joint {
        let of_it = of_material.iter().filter(|c| c.joint() == given.joint);
        let of_it: Vec<Candidate<'a>> = of_it.copied().collect();
        unfit = target.and_then(|t| why_not(&of_it, t));
    }
    asked.narrow(|c| c.agrees(ChoiceField::Joint, &choice));
    let of_joint: Vec<Candidate<'a>> = of_material
        .iter()
        .filter(|c| choice.joint.is_some_and(|joint| of_the_joint(c, joint)))
        .copied()
        .collect();
    let fitting: Vec<Candidate<'a>> = of_joint.iter().filter(|c| fits(c)).copied().collect();

    // The shape: one that the material and the joint have and that goes to
    // the end. A shape that does not go there gives way to a pipe where one
    // does.
    let shape_there = |list: &[Candidate<'a>], shape| list.iter().any(|c| c.is_of(shape));
    let offered = to_offer(&of_joint);
    let wanted = if leads(ChoiceField::Shape, given.shape.is_some()) {
        given
            .shape
            .filter(|shape| shape_there(&asked.able, *shape))
            .or_else(|| asked.able.first().map(|c| c.size.shape))
    } else {
        given.shape
    };
    // (With a component that stays, also where the end's joint has none.)
    let goes_with_it = stays && led;
    let shapes: Vec<Tile<PipeShape>> = PipeShape::ALL
        .into_iter()
        .filter(|shape| *shape != PipeShape::Gasket)
        .map(|value| Tile {
            value,
            possible: shape_there(&offered, value)
                || kept(given.shape == Some(value) && shape_there(&of_joint, value))
                || (goes_with_it && wanted == Some(value)),
        })
        .collect();
    let shape_order: Vec<PipeShape> = shapes.iter().map(|t| t.value).collect();
    let possible = |s| shapes.iter().any(|t| t.value == s && t.possible);
    let gives_way = target.is_some()
        && wanted.is_some_and(|s| !possible(s) && shape_there(&of_joint, s))
        && possible(PipeShape::Pipe);
    let wanted = if gives_way {
        Some(PipeShape::Pipe)
    } else {
        wanted
    };
    choice.shape = nearest(&shape_order, wanted, possible);
    if given.shape.is_some() && choice.shape != given.shape {
        moved.push(ChoiceField::Shape);
        let of_it = of_joint
            .iter()
            .filter(|c| given.shape.is_some_and(|shape| c.is_of(shape)));
        let of_it: Vec<Candidate<'a>> = of_it.copied().collect();
        unfit = unfit.or_else(|| target.and_then(|t| why_not(&of_it, t)));
    }
    asked.narrow(|c| c.agrees(ChoiceField::Shape, &choice));
    let mut of_shape: Vec<Candidate<'a>> = fitting
        .iter()
        .filter(|c| choice.shape.is_some_and(|shape| c.is_of(shape)))
        .copied()
        .collect();
    // (The shape's own before the reducers beside them.)
    of_shape.sort_by_key(|c| Some(c.size.shape) != choice.shape);

    // The other end's side, asked where both are there.
    let sides: BTreeSet<bool> = of_shape
        .iter()
        .filter_map(|c| c.other_side())
        .map(|side| side == MountThreadSide::Outside)
        .collect();
    let other_ends = if sides.len() == 2 {
        vec![MountThreadSide::Inside, MountThreadSide::Outside]
    } else {
        Vec::new()
    };
    let side_led = leads(ChoiceField::OtherEnd, given.other_end.is_some());
    let is_asked = |c: &Candidate<'a>| given.component.as_ref() == Some(&c.key());
    choice.other_end = if other_ends.is_empty() {
        None
    } else {
        let sides = || asked.able.iter().filter_map(Candidate::other_side);
        let wanted = given.other_end.or(Some(MountThreadSide::Inside));
        let own = sides()
            .find(|side| Some(*side) == wanted)
            .or_else(|| sides().next());
        own.filter(|_| side_led).or(wanted)
    };
    // (A component asked for whose other ends have no side stays.)
    let of_side: Vec<Candidate<'a>> = of_shape
        .iter()
        .filter(|c| {
            choice.other_end.is_none()
                || c.other_side() == choice.other_end
                || (side_led && is_asked(c) && c.other_side().is_none())
        })
        .copied()
        .collect();
    asked.narrow(|c| c.agrees(ChoiceField::OtherEnd, &choice));

    // The size at the connected end: one by hand stays, else the clicked
    // end's, else the last one.
    let mut by_size: Vec<(f64, String)> = Vec::new();
    for c in &of_side {
        let name = c.size_name();
        if !by_size.iter().any(|(_, other)| same_name(other, &name)) {
            by_size.push((c.diameter(), name));
        }
    }
    by_size.sort_by(|a, b| a.0.total_cmp(&b.0));
    let sizes: Vec<String> = by_size.iter().map(|(_, name)| name.clone()).collect();
    // Of the component asked for, where that leads.
    let mut among: Vec<Candidate<'a>> = of_side.clone();
    if leads(ChoiceField::Size, given.size.is_some()) && among.iter().any(is_asked) {
        among.retain(is_asked);
    }
    let there = |name: &str| among.iter().any(|c| same_name(&c.size_name(), name));
    // A hole or a round end of an ordinary body asks for the nearest size.
    let nearest_size = match target {
        Some(t @ Target::Round { diameter, .. }) if diameter.is_some() => among
            .iter()
            .filter_map(|c| Some((t.takes(&c.pipe_end()?).ok()?, c.size_name())))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, name)| name),
        _ => None,
    };
    let size_wanted = if by_hand(ChoiceField::Size) {
        given.size.clone()
    } else {
        nearest_size.or_else(|| given.size.clone())
    };
    let known = size_wanted
        .as_ref()
        .and_then(|wanted| sizes.iter().find(|name| same_name(name, wanted)))
        .filter(|name| there(name));
    let mut size_gone = false;
    choice.size = match known {
        Some(name) => Some(name.clone()),
        None if by_hand(ChoiceField::Size) && given.size.is_some() && target.is_some() => {
            size_gone = true;
            given.size.clone()
        }
        // The nearest pipe to the last one, by the diameter it has in any
        // component of the libraries.
        None => {
            let last = given.size.as_ref().and_then(|wanted| {
                all.iter()
                    .find(|c| same_name(&c.size_name(), wanted))
                    .map(Candidate::diameter)
            });
            let near = by_size
                .iter()
                .filter(|(_, name)| there(name))
                .min_by(|a, b| {
                    let off = |d: f64| last.map_or(0.0, |last| (d - last).abs());
                    off(a.0).total_cmp(&off(b.0))
                });
            // (With a component that stays, its size does where no other has
            // one for the end.)
            near.map(|(_, name)| name.clone())
                .or_else(|| given.size.clone().filter(|_| stays))
        }
    };
    if given.size.is_some() && known.is_none() && choice.size != given.size {
        moved.push(ChoiceField::Size);
    }
    let of_size: Vec<Candidate<'a>> = of_side
        .iter()
        .filter(|c| {
            choice
                .size
                .as_ref()
                .is_some_and(|size| same_name(&c.size_name(), size))
        })
        .copied()
        .collect();

    // The supplier and the standard, each a filter where there is more than
    // one; a filter that leaves nothing is let go.
    let suppliers = each_once(of_size.iter().flat_map(|c| &c.size.suppliers));
    let standards = each_once(of_size.iter().flat_map(|c| &c.size.standards));
    let filter = |list: Vec<Candidate<'a>>,
                  wanted: &mut Option<String>,
                  names: fn(&PipingSize) -> &Vec<String>| {
        let Some(name) = wanted.clone() else {
            return list;
        };
        let kept: Vec<Candidate<'a>> = list
            .iter()
            .filter(|c| has_name(names(c.size), &name))
            .copied()
            .collect();
        if kept.is_empty() {
            *wanted = None;
            list
        } else {
            kept
        }
    };
    let left = filter(of_size, &mut choice.supplier, |s| &s.suppliers);
    let left = filter(left, &mut choice.standard, |s| &s.standards);

    // The component, asked where several still fit: by hand, else one with
    // the wall of the clicked end, the last one before another. One by hand
    // that does not fit stays and is shown with those that do.
    let wall = target.and_then(Target::wall);
    let followed = |field| wall.filter(|_| !edit && !by_hand(field));
    let mut components: Vec<(ComponentKey, String)> = Vec::new();
    for c in &left {
        let key = c.key();
        if !components.iter().any(|(k, _)| *k == key) {
            components.push((key, c.part.name.clone()));
        }
    }
    let among = of_wall(&left, followed(ChoiceField::Component));
    let wanted = given
        .component
        .clone()
        .filter(|wanted| among.iter().any(|c| c.key() == *wanted));
    if stays {
        choice.component.clone_from(&given.component);
        if let Some(own) = asked.able.first() {
            components.insert(0, (own.key(), own.part.name.clone()));
        }
    } else {
        if given.component.is_some() && wanted.is_none() && component_by_hand {
            moved.push(ChoiceField::Component);
            // The one in its place was chosen by nobody.
            choice.by_hand.remove(&ChoiceField::Component);
        }
        choice.component = wanted.or_else(|| best(&among, &given.options, wall).map(|c| c.key()));
    }
    let of_component: Vec<Candidate<'a>> = left
        .iter()
        .filter(|c| choice.component.as_ref() == Some(&c.key()))
        .copied()
        .collect();

    // Its connected end, the first that fits unless another is asked for. An
    // end's name is its component's: one given with a component that is no
    // longer the chosen one says nothing of this one's ends.
    let same_component = given.component.is_none() || given.component == choice.component;
    let mut connected_ends: Vec<String> = Vec::new();
    for c in &of_component {
        if !connected_ends.iter().any(|name| name == c.end_name()) {
            connected_ends.push(c.end_name().to_owned());
        }
    }
    choice.connected_end = given
        .connected_end
        .clone()
        .filter(|name| same_component && connected_ends.contains(name))
        .or_else(|| best(&of_component, &given.options, wall).map(|c| c.end_name().to_owned()))
        .or_else(|| given.connected_end.clone().filter(|_| stays));
    let of_end: Vec<Candidate<'a>> = of_component
        .iter()
        .filter(|c| choice.connected_end.as_deref() == Some(c.end_name()))
        .copied()
        .collect();

    // A reducer has its sizes both ways, from the clicked end's to smaller
    // ones and to larger ones: all of them are offered, and one chosen by
    // hand that is only there the other way round turns it.
    let turns = connected_ends.len() > 1
        && of_component
            .iter()
            .all(|c| c.size.shape == PipeShape::Reducer);
    let mut open = if turns {
        of_component.clone()
    } else {
        of_end.clone()
    };

    // What is still open are the component's own options, in the order in
    // which they decide, each narrowed by those before it. One that follows
    // from the others is not asked.
    let mut among = of_wall(&of_end, followed(ChoiceField::Options));
    if target.is_some() && !edit && !by_hand(ChoiceField::Options) {
        among = of_bore(among);
    }
    let mut options = Vec::new();
    for name in deciding(&open) {
        let mut values: Vec<String> = Vec::new();
        for value in open.iter().filter_map(|c| c.option(name)) {
            if !values.contains(value) {
                values.push(value.clone());
            }
        }
        let there = |list: &[Candidate<'a>], value: &String| {
            list.iter().any(|c| c.option(name) == Some(value))
        };
        let turned = turns && by_hand(ChoiceField::Options);
        let value = given
            .options
            .get(name)
            .filter(|value| there(&among, value) || (turned && there(&open, value)))
            .or_else(|| best(&among, &given.options, wall)?.option(name))
            .cloned();
        let Some(value) = value else {
            continue;
        };
        for list in [&mut open, &mut among] {
            list.retain(|c| c.option(name) == Some(&value));
        }
        if among.is_empty() {
            among.clone_from(&open);
        }
        if values.len() > 1 {
            options.push(OpenOption {
                name: name.to_owned(),
                values,
                value,
            });
        }
    }
    let picked = among.first().map(Candidate::picked);
    let elsewhere =
        given.component.is_some() && asked.refused.is_none() && !left.iter().any(is_asked);
    let replaced = picked.as_ref().filter(|_| elsewhere).map(|picked| {
        let now = &picked.name;
        match all.iter().find(|c| is_asked(c)) {
            Some(c) => format!(
                "{} does not go with the other choices. {now} is placed instead.",
                c.part.name
            ),
            None => format!(
                "The component asked for is not among the piping components on this computer. \
                 {now} is placed instead."
            ),
        }
    });
    if let (true, Some(picked)) = (turns, &picked) {
        choice.connected_end = Some(picked.end_name().to_owned());
    }
    let other_value = |option: &OpenOption| {
        let value = given.options.get(&option.name);
        value.is_some_and(|value| *value != option.value)
    };
    if options.iter().any(other_value) {
        moved.push(ChoiceField::Options);
    }
    choice.options.retain(|name, value| {
        let now = picked.as_ref().and_then(|p| p.size.options.get(name));
        stays || now.is_some_and(|now| now == value)
    });
    let notes = match (&picked, target.and_then(Target::end)) {
        (Some(picked), Some(end)) => picked
            .pipe_end()
            .and_then(|own| fit(&own, end).ok())
            .unwrap_or_default(),
        _ => Vec::new(),
    };

    let problem = if picked.is_some() {
        None
    } else if all.is_empty() {
        Some(NoneLeft::Libraries)
    } else if stays && !(size_gone && asked.fits_otherwise) {
        asked.refused
    } else if size_gone {
        Some(NoneLeft::Size)
    } else {
        // Why the shape that was chosen does not go to the end.
        let of_shape: Vec<Candidate<'a>> = of_joint
            .iter()
            .filter(|c| choice.shape.is_some_and(|shape| c.is_of(shape)))
            .copied()
            .collect();
        Some(match target.and_then(|t| why_not(&of_shape, t)) {
            Some(why) => NoneLeft::End(why),
            None if target.is_some() => NoneLeft::Material,
            None => NoneLeft::Filter,
        })
    };
    Chosen {
        materials,
        joints,
        shapes,
        other_ends,
        sizes,
        components,
        suppliers,
        standards,
        options,
        connected_ends,
        choice,
        moved,
        picked,
        notes,
        problem,
        unfit,
        refused: asked.refused,
        replaced,
    }
}
