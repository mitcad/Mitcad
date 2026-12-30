// SPDX-License-Identifier: MIT
//! Piping components of the libraries (mitcad#7161; `docs/libraries.md`,
//! "Piping components"): what a component's `piping` block in the manifest
//! says ([`PipingBlock`]), the pipe ends of its design in each of its sizes
//! ([`design_ends`], which a library's index keeps), and a component of the
//! libraries on this computer with both ([`PipingPart`]).
//!
//! The ends are read once for every size when the index is written, so that
//! choosing a component reads no design.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::configurations::{Domain, DomainValue};
use crate::document::listed_mounts;
use crate::features::joint::MountSpec;
use crate::features::{MountThreadSide, PortJoint};
use crate::part_options::{PartValue, configure_state};
use crate::pipe_fit::PipeEnd;
use crate::{DocState, MountKind};

/// What a piping component is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipeShape {
    Pipe,
    #[serde(rename = "elbow_90")]
    Elbow90,
    #[serde(rename = "elbow_45")]
    Elbow45,
    Tee,
    Cross,
    Reducer,
    Coupling,
    Nipple,
    Union,
    Cap,
    Flange,
    /// What lies between two flanges; it is no shape of the panel's.
    Gasket,
}

impl PipeShape {
    /// The shapes in the panel's order.
    pub const ALL: [Self; 12] = [
        Self::Pipe,
        Self::Elbow90,
        Self::Elbow45,
        Self::Tee,
        Self::Cross,
        Self::Reducer,
        Self::Coupling,
        Self::Nipple,
        Self::Union,
        Self::Cap,
        Self::Flange,
        Self::Gasket,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pipe => "pipe",
            Self::Elbow90 => "elbow_90",
            Self::Elbow45 => "elbow_45",
            Self::Tee => "tee",
            Self::Cross => "cross",
            Self::Reducer => "reducer",
            Self::Coupling => "coupling",
            Self::Nipple => "nipple",
            Self::Union => "union",
            Self::Cap => "cap",
            Self::Flange => "flange",
            Self::Gasket => "gasket",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shape| shape.as_str() == name)
    }

    /// How many pipe ends such a component has.
    pub fn ends(self) -> std::ops::RangeInclusive<usize> {
        match self {
            Self::Pipe
            | Self::Elbow90
            | Self::Elbow45
            | Self::Reducer
            | Self::Coupling
            | Self::Nipple
            | Self::Union
            | Self::Gasket => 2..=2,
            Self::Tee => 3..=3,
            Self::Cross => 4..=4,
            Self::Cap => 1..=1,
            // A blind flange has no end for a pipe.
            Self::Flange => 1..=2,
        }
    }
}

/// The materials in the panel's order; others follow by their names.
pub const PIPE_MATERIALS: [&str; 11] = [
    "Stainless steel",
    "Steel",
    "Malleable iron",
    "Cast iron",
    "Brass",
    "Bronze",
    "Copper",
    "Aluminum",
    "PVC",
    "Polypropylene",
    "Polyethylene",
];

/// The place of a material in the panel's list.
pub fn material_order(name: &str) -> (usize, String) {
    let known = PIPE_MATERIALS
        .iter()
        .position(|known| known.eq_ignore_ascii_case(name.trim()))
        .unwrap_or(PIPE_MATERIALS.len());
    (known, name.trim().to_lowercase())
}

/// A field of the block that is one for the whole design, or follows one of
/// its options: `"steel"`, `{"option": "Grade", "values": {"1.4404":
/// "Stainless steel"}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ByOption<T> {
    One(T),
    #[serde(rename_all = "snake_case")]
    Option {
        option: String,
        values: BTreeMap<String, T>,
    },
}

impl<T> ByOption<T> {
    /// The value in a size with the options `options`; None when the option
    /// has a value the block does not list.
    pub fn of<'a>(&'a self, options: &BTreeMap<String, String>) -> Option<&'a T> {
        match self {
            Self::One(value) => Some(value),
            Self::Option { option, values } => values.get(options.get(option)?),
        }
    }

    /// Every value it can have.
    pub fn all(&self) -> Vec<&T> {
        match self {
            Self::One(value) => vec![value],
            Self::Option { values, .. } => values.values().collect(),
        }
    }

    /// The option it follows.
    pub fn option(&self) -> Option<&str> {
        match self {
            Self::One(_) => None,
            Self::Option { option, .. } => Some(option),
        }
    }
}

/// A pipe's length: the design's parameter that sets it and its limits, as
/// Build's `length` writes them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipeLength {
    pub parameter: String,
    /// Lengths as texts with a unit (`50 mm`, `6 m`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<String>,
}

/// An end as the block lists it: a mount frame of the design with a `port`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockEnd {
    pub name: String,
    pub joint: PortJoint,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<MountThreadSide>,
}

/// A library component's `piping`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipingBlock {
    pub shape: ByOption<PipeShape>,
    /// The material group the panel lists it in (`Stainless steel`).
    pub material: ByOption<String>,
    /// A pipe's length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<PipeLength>,
    pub ends: Vec<BlockEnd>,
}

impl PipingBlock {
    /// The block of a manifest's value.
    pub fn of(value: &serde_json::Value) -> Result<Self, String> {
        // (Said here in words: a shape or a material that is no text is read
        // as one that follows an option.)
        if let Some(shape) = value.get("shape").and_then(|s| s.as_str())
            && PipeShape::named(shape).is_none()
        {
            return Err(format!("there is no shape {shape}"));
        }
        serde_json::from_value(value.clone()).map_err(|e| e.to_string())
    }

    /// What is wrong with it by itself, each in words.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let shapes = self.shape.all();
        if shapes.is_empty() {
            out.push("piping: the shape lists no values".to_owned());
        }
        if self.material.all().is_empty() {
            out.push("piping: the material lists no values".to_owned());
        }
        if self.material.all().iter().any(|m| m.trim().is_empty()) {
            out.push("piping: a material without a name".to_owned());
        }
        let mut names = BTreeSet::new();
        for end in &self.ends {
            if !names.insert(end.name.as_str()) {
                out.push(format!("piping: the end {} is listed twice", end.name));
            }
            if end.joint.has_sides() != end.side.is_some() {
                out.push(format!(
                    "piping: the end {}: a joint whose ends go into each other has a side, a butt \
                     weld and a flange have none",
                    end.name
                ));
            }
        }
        for shape in &shapes {
            let wanted = shape.ends();
            if !wanted.contains(&self.ends.len()) {
                out.push(format!(
                    "piping: a component of the shape {} has {} ends, not {}",
                    shape.as_str(),
                    if wanted.start() == wanted.end() {
                        wanted.start().to_string()
                    } else {
                        format!("{} or {}", wanted.start(), wanted.end())
                    },
                    self.ends.len()
                ));
            }
        }
        let pipe = shapes.iter().any(|s| **s == PipeShape::Pipe);
        match (&self.length, pipe) {
            (None, true) => out.push("piping: a pipe gives its length".to_owned()),
            (Some(_), false) => out.push("piping: only a pipe has a length".to_owned()),
            _ => {}
        }
        if let Some(length) = &self.length {
            let limit = |text: &Option<String>| text.as_deref().map(length_mm).transpose();
            match (limit(&length.min), limit(&length.max)) {
                (Ok(min), Ok(max)) => {
                    if min.is_some_and(|v| v <= 0.0) || max.is_some_and(|v| v <= 0.0) {
                        out.push("piping: the length's limits are above 0".to_owned());
                    } else if let (Some(min), Some(max)) = (min, max)
                        && min > max
                    {
                        out.push(
                            "piping: the shortest length is longer than the longest".to_owned(),
                        );
                    }
                }
                (Err(e), _) | (_, Err(e)) => out.push(format!("piping: the length's limits: {e}")),
            }
        }
        out
    }
}

/// A constant length, mm (`50 mm`, `6 m`).
pub fn length_mm(text: &str) -> Result<f64, String> {
    let unit = crate::expr::Unit::MM;
    let context = crate::parameters::default_context();
    crate::expr::evaluate(text, &(), &context, unit)
        .ok()
        .filter(|q| q.dims == unit.dims() && q.value.is_finite())
        .map(|q| q.value)
        .ok_or_else(|| format!("{text} is no length"))
}

/// A pipe end of a design in one of its sizes: a mount frame with a `port`,
/// evaluated, its thread's size as its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DesignEnd(pub MountSpec);

impl DesignEnd {
    pub fn name(&self) -> &str {
        &self.0.name
    }

    pub fn kind(&self) -> MountKind {
        self.0.kind
    }

    pub fn end(&self) -> Option<PipeEnd> {
        PipeEnd::of(&self.0)
    }
}

/// The pipe ends of a design in one of its sizes, and how that size is
/// chosen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DesignEnds {
    /// The row of its table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<String>,
    /// The values of the options that no row gives, as the expressions that
    /// choose them (`'DN 25'`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
    /// The options' values as texts (`DN 25`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, String>,
    pub ends: Vec<DesignEnd>,
}

/// The most sizes of one design that are looked through.
pub const MOST_SIZES: usize = 5000;

/// Whether a design has a pipe end.
pub fn has_ends(design: &DocState) -> bool {
    design.features.iter().any(|entry| {
        matches!(&entry.def, crate::features::FeatureDef::JointOrigin(def)
            if def.mount.as_ref().is_some_and(|m| m.port.is_some()))
    })
}

fn ends_of(state: &DocState) -> Vec<DesignEnd> {
    listed_mounts(state)
        .into_iter()
        .filter(|(_, spec)| spec.port.is_some())
        .map(|(_, spec)| DesignEnd(spec.numbers()))
        .collect()
}

/// Values of a design's options as a part takes them, and the expressions
/// that choose them.
type Combination = (Vec<(String, PartValue)>, BTreeMap<String, String>);

/// The `at`th combination of the values of `lists`, the first option
/// changing slowest, as the choosers list them.
fn combination(
    design: &DocState,
    lists: &[(String, Vec<DomainValue>)],
    at: usize,
) -> Result<Combination, String> {
    let mut rest = at;
    let mut values = Vec::with_capacity(lists.len());
    let mut expressions = BTreeMap::new();
    for (name, domain) in lists.iter().rev() {
        let chosen = &domain[rest % domain.len()];
        rest /= domain.len();
        let value = serde_json::Value::String(chosen.expression.clone());
        values.push((
            name.clone(),
            crate::part_options::command_value(&design.parameters, name, &value)?,
        ));
        expressions.insert(name.clone(), chosen.expression.clone());
    }
    values.reverse();
    Ok((values, expressions))
}

/// The options of a design that no row gives, each with its listed values: a
/// closed table's open options, else all those of an open table. `length`
/// is none of them, nor is one whose value follows from the others.
fn listed_options(
    design: &DocState,
    length: Option<&str>,
) -> Result<Vec<(String, Vec<DomainValue>)>, String> {
    let table = &design.configurations;
    Ok(table
        .option_reports(&design.parameters)?
        .into_iter()
        .filter(|report| !report.driven && Some(report.name.as_str()) != length)
        .filter(|report| !table.closed || table.is_open(&report.name))
        .filter_map(|report| match report.domain {
            Domain::List(values) if !values.is_empty() => Some((report.name, values)),
            _ => None,
        })
        .collect())
}

/// Whether `sizes`, the ends that a library's index keeps of `design`, were
/// written before an index had the values of the options that the rows leave
/// open (mitcad#7429): the design has such options, and no size gives one.
/// They are then right for the rows with those options as they are saved,
/// and say nothing of their other values.
pub fn lacks_open_values(design: &DocState, sizes: &[DesignEnds], length: Option<&str>) -> bool {
    design.configurations.closed
        && !sizes.is_empty()
        && sizes
            .iter()
            .all(|size| size.config.is_some() && size.values.is_empty())
        && listed_options(design, length).is_ok_and(|options| !options.is_empty())
}

/// The pipe ends of a design in every size it has: its table's rows, each
/// with the listed values of the options no row gives (a closed table's
/// open options: a material, the form of a flange's face), else the
/// combinations of the listed values of an open table's options, as far as
/// its rules allow them, else the design as it is. `length` is the option a
/// pipe is cut to length by: it sets no size. Empty for a design without
/// pipe ends.
pub fn design_ends(
    design: &DocState,
    label: &str,
    length: Option<&str>,
) -> Result<Vec<DesignEnds>, String> {
    ends_in_sizes(design, label, length, true)
}

/// The pipe ends of a closed table's rows alone, with the open options as
/// they are saved: what is offered of a component that is installed and has
/// more sizes with those options than are looked through (mitcad#7573).
/// `library check` refuses such a component.
pub fn row_ends(
    design: &DocState,
    label: &str,
    length: Option<&str>,
) -> Result<Vec<DesignEnds>, String> {
    ends_in_sizes(design, label, length, false)
}

/// [`design_ends`]; [`row_ends`] of a closed table without `open`.
fn ends_in_sizes(
    design: &DocState,
    label: &str,
    length: Option<&str>,
    open: bool,
) -> Result<Vec<DesignEnds>, String> {
    if !has_ends(design) {
        return Ok(Vec::new());
    }
    let table = &design.configurations;
    let texts = |state: &DocState| {
        let mut texts = state.configurations.designation_values(&state.parameters);
        if let Some(length) = length {
            texts.remove(length);
        }
        texts
    };
    let configured = |config: Option<&str>, values: &[(String, PartValue)]| {
        configure_state(design, label, config, values, &Default::default())
    };
    let by_rows = table.closed || table.options.is_empty();
    if by_rows && table.rows.is_empty() {
        return Ok(vec![DesignEnds {
            config: None,
            values: BTreeMap::new(),
            options: texts(design),
            ends: ends_of(design),
        }]);
    }
    // The options that no row gives, each with its list of values.
    let lists = if by_rows && !open {
        Vec::new()
    } else {
        listed_options(design, length)?
    };
    let rows = if by_rows { table.rows.len() } else { 1 };
    let count = lists
        .iter()
        .try_fold(1usize, |n, (_, values)| n.checked_mul(values.len()));
    let Some(count) =
        count.filter(|n| n.checked_mul(rows).is_some_and(|sizes| sizes <= MOST_SIZES))
    else {
        return Err(format!("it has more than {MOST_SIZES} sizes"));
    };
    if by_rows {
        let mut sizes: Vec<DesignEnds> = Vec::new();
        for row in &table.rows {
            let mut add = |values: BTreeMap<String, String>, state: &DocState| {
                let size = DesignEnds {
                    config: Some(row.name.clone()),
                    values,
                    options: texts(state),
                    ends: ends_of(state),
                };
                // (Rows that differ in nothing but the length are one size.)
                let same = |other: &DesignEnds| {
                    !size.options.is_empty()
                        && other.options == size.options
                        && other.ends == size.ends
                };
                if length.is_none() || !sizes.iter().any(same) {
                    sizes.push(size);
                }
            };
            let mut any = false;
            for at in 0..count {
                let (values, expressions) = combination(design, &lists, at)?;
                let made = configured(Some(&row.name), &values)?;
                // A value that the rules do not have with the row is no size.
                let moved = made
                    .moves
                    .iter()
                    .any(|m| lists.iter().any(|(name, _)| *name == m.option));
                if !lists.is_empty() && (made.broken.is_some() || moved) {
                    continue;
                }
                any = true;
                add(expressions, &made.state);
            }
            // The row with the options as the rules set them.
            if !any {
                add(BTreeMap::new(), &configured(Some(&row.name), &[])?.state);
            }
        }
        return Ok(sizes);
    }
    let mut sizes = Vec::with_capacity(count);
    for at in 0..count {
        let (values, expressions) = combination(design, &lists, at)?;
        // A combination the rules move is no size of its own.
        let made = configured(None, &values)?;
        if made.broken.is_some() || !made.moves.is_empty() {
            continue;
        }
        sizes.push(DesignEnds {
            config: None,
            values: expressions,
            options: texts(&made.state),
            ends: ends_of(&made.state),
        });
    }
    Ok(sizes)
}

/// A size of a piping component: how it is chosen, what it is, its ends and
/// what its row says of its standards and suppliers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PipingSize {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, String>,
    pub shape: PipeShape,
    pub material: String,
    pub ends: Vec<DesignEnd>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standards: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suppliers: Vec<String>,
}

/// A pipe's length in a library: the option that sets it and its limits,
/// mm.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PipeCut {
    pub parameter: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// A piping component of a library on this computer, or of one that MitCad
/// Cloud lets the account download.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PipingPart {
    pub library: String,
    pub library_name: String,
    pub url: String,
    pub rev: String,
    /// Who gets the library from MitCad Cloud: `everyone`, `pro` or
    /// `enterprise`; empty when it is not known.
    pub access: String,
    pub component: String,
    pub name: String,
    pub length: Option<PipeCut>,
    pub sizes: Vec<PipingSize>,
    /// The version of its library that MitCad Cloud offers, while the
    /// library is not on this computer (`rev` is then empty): it is got
    /// before the component is placed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offered: Option<String>,
    /// Its design's options in the order of its table, in which they decide
    /// one another: a size, its wall, the ends, the material. Empty when it
    /// is not known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// Whether it offers Modeled Threads; None when that differs by its
    /// size and options, or is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threads: Option<bool>,
}

impl PipingPart {
    /// Whether the component in this size offers Modeled Threads: where its
    /// sizes differ, one that has a threaded end.
    pub fn offers_threads(&self, size: &PipingSize) -> bool {
        self.threads.unwrap_or_else(|| {
            let mut ends = size.ends.iter().filter_map(DesignEnd::end);
            ends.any(|end| end.joint() == PortJoint::Thread)
        })
    }
}

/// Gives the standards and the suppliers of a component's row, by the row's
/// name and its options' values.
pub type RowNames<'a> =
    dyn Fn(Option<&str>, &BTreeMap<String, String>) -> (Vec<String>, Vec<String>) + 'a;

/// The sizes of a component from its block, its design's ends and its rows'
/// standards and suppliers, which `row` gives.
pub fn part_sizes(
    block: &PipingBlock,
    ends: Vec<DesignEnds>,
    row: &RowNames<'_>,
) -> Vec<PipingSize> {
    ends.into_iter()
        .filter_map(|size| {
            let shape = *block.shape.of(&size.options)?;
            let material = block.material.of(&size.options)?.trim().to_owned();
            let (standards, suppliers) = row(size.config.as_deref(), &size.options);
            Some(PipingSize {
                shape,
                material,
                standards,
                suppliers,
                config: size.config,
                values: size.values,
                options: size.options,
                ends: size.ends,
            })
        })
        .collect()
}

impl PipeCut {
    /// The length a block gives; its limits are checked with the library.
    pub fn of(block: &PipingBlock) -> Option<Self> {
        let length = block.length.as_ref()?;
        let limit = |text: &Option<String>| text.as_deref().and_then(|t| length_mm(t).ok());
        Some(Self {
            parameter: length.parameter.clone(),
            min: limit(&length.min),
            max: limit(&length.max),
        })
    }
}

/// How an end is joined: its joint and its side.
type Joined = (PortJoint, Option<MountThreadSide>);

/// The ends of a size that are joined otherwise than the block says, by
/// their places in it.
type Unlike = Vec<(usize, Joined)>;

/// The values of the open options in a size.
type OpenValues = Vec<Option<String>>;

fn joined_text((joint, side): Joined) -> String {
    match side {
        Some(side) => format!("{} {}", joint.as_str(), side.as_str()),
        None => joint.as_str().to_owned(),
    }
}

/// What is wrong between the joints that a block states and those of the
/// design in its sizes, each in words. The block states one joint of each
/// end; an option that the rows leave open may give an end another one
/// (threaded or plain ends, mitcad#7573), which is then the design's to
/// say. So the ends of the block are, all together, those of one choice of
/// those options, and in that choice they are the same in every row that
/// has it. (An end that a size does not have is told apart.)
fn joint_problems(block: &PipingBlock, sizes: &[DesignEnds]) -> Vec<String> {
    let unlike = |size: &DesignEnds| -> Unlike {
        let ends = block.ends.iter().enumerate();
        ends.filter_map(|(at, listed)| {
            let own = size.ends.iter().find(|end| end.name() == listed.name)?;
            let port = own.0.port.as_ref()?;
            let own = (port.joint, port.side);
            (own != (listed.joint, listed.side)).then_some((at, own))
        })
        .collect()
    };
    let open: BTreeSet<&String> = sizes.iter().flat_map(|size| size.values.keys()).collect();
    let choice = |size: &DesignEnds| -> OpenValues {
        open.iter()
            .map(|name| size.options.get(*name).cloned())
            .collect()
    };
    let found: Vec<(Unlike, OpenValues)> = sizes
        .iter()
        .map(|size| (unlike(size), choice(size)))
        .collect();
    let stated: BTreeSet<&OpenValues> = found
        .iter()
        .filter(|(unlike, _)| unlike.is_empty())
        .map(|(_, choice)| choice)
        .collect();
    // The joints of the design that contradict the block, by its ends.
    let mut wrong: Vec<Vec<Joined>> = vec![Vec::new(); block.ends.len()];
    for (unlike, choice) in &found {
        if stated.is_empty() || stated.contains(choice) {
            for (at, own) in unlike {
                if !wrong[*at].contains(own) {
                    wrong[*at].push(*own);
                }
            }
        }
    }
    let in_block = |at: usize| (block.ends[at].joint, block.ends[at].side);
    if stated.is_empty() {
        // An end that some choice has as the block says is not named where
        // another one is wrong in all of them.
        let always: Vec<bool> = (0..block.ends.len())
            .map(|at| {
                found
                    .iter()
                    .all(|(unlike, _)| unlike.iter().any(|(k, _)| *k == at))
            })
            .collect();
        if !always.contains(&true) {
            let ends: Vec<String> = (0..block.ends.len())
                .map(|at| format!("{} {}", block.ends[at].name, joined_text(in_block(at))))
                .collect();
            return vec![format!(
                "piping: no choice of the design has all the ends as the manifest lists them: {}",
                ends.join(", ")
            )];
        }
        for (own, always) in wrong.iter_mut().zip(always) {
            if !always {
                own.clear();
            }
        }
    }
    let told = wrong.iter().enumerate().filter(|(_, own)| !own.is_empty());
    told.map(|(at, own)| {
        let own: Vec<String> = own.iter().copied().map(joined_text).collect();
        format!(
            "piping: the end {} is {} in the manifest and {} in the design",
            block.ends[at].name,
            joined_text(in_block(at)),
            own.join(" or ")
        )
    })
    .collect()
}

/// What is wrong between a block and its design, each in words: its ends
/// are the design's pipe ends, joined as the design has them in one choice
/// of its open options ([`joint_problems`]), the options it follows are the
/// design's and list all their values, and a pipe's length is an option of
/// the design.
pub fn design_problems(block: &PipingBlock, design: &DocState, label: &str) -> Vec<String> {
    let mut out = Vec::new();
    let params = &design.parameters;
    let user_length = |name: &str| {
        params.find(name).is_some_and(|id| {
            params.owner(id).is_none()
                && params
                    .get(id)
                    .is_some_and(|p| p.unit().dims() == crate::expr::Unit::MM.dims())
        })
    };
    let length = block.length.as_ref().map(|l| l.parameter.as_str());
    if let Some(name) = length {
        if !user_length(name) {
            out.push(format!(
                "piping: the length's parameter {name} is no length parameter of the design"
            ));
        } else if !design.configurations.options.iter().any(|o| o == name) {
            out.push(format!(
                "piping: the length's parameter {name} is no option of the design"
            ));
        }
    }
    let followed = [block.shape.option(), block.material.option()];
    for option in followed.into_iter().flatten() {
        if !design.configurations.options.iter().any(|o| o == option) {
            out.push(format!("piping: the design has no option {option}"));
        }
    }
    let sizes = match design_ends(design, label, length) {
        Ok(sizes) => sizes,
        Err(e) => {
            out.push(format!(
                "piping: the ends of the design cannot be read: {e}"
            ));
            return out;
        }
    };
    if sizes.is_empty() {
        out.push("piping: no mount frame of the design is a pipe end (port)".to_owned());
        return out;
    }
    let mut add = |problem: String| {
        if !out.contains(&problem) {
            out.push(problem);
        }
    };
    for problem in joint_problems(block, &sizes) {
        add(problem);
    }
    for size in &sizes {
        for option in followed.into_iter().flatten() {
            let missing = match (&block.shape, &block.material) {
                (ByOption::Option { option: o, values }, _) if o == option => size
                    .options
                    .get(option)
                    .is_some_and(|v| !values.contains_key(v)),
                (_, ByOption::Option { option: o, values }) if o == option => size
                    .options
                    .get(option)
                    .is_some_and(|v| !values.contains_key(v)),
                _ => false,
            };
            if missing {
                add(format!(
                    "piping: the value {} of the option {option} is not listed",
                    size.options.get(option).cloned().unwrap_or_default()
                ));
            }
        }
        for listed in &block.ends {
            if !size.ends.iter().any(|end| end.name() == listed.name) {
                add(format!(
                    "piping: the end {} is no pipe end of the design (a mount frame with a port)",
                    listed.name
                ));
            }
        }
        for end in &size.ends {
            if !block.ends.iter().any(|listed| listed.name == end.name()) {
                add(format!(
                    "piping: the pipe end {} of the design is not in the block's ends",
                    end.name()
                ));
            }
            let is_flange = end.0.port.as_ref().and_then(|p| p.bolts.as_ref());
            let gasket = block.shape.of(&size.options) == Some(&PipeShape::Gasket);
            if let Some(bolts) = is_flange
                && bolts.thickness.is_none()
                && !gasket
            {
                add(format!(
                    "piping: the flange end {} gives no thickness for its bolts",
                    end.name()
                ));
            }
        }
    }
    out
}
