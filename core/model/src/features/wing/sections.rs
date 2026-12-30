// SPDX-License-Identifier: MIT
//! The edits of a wing's sections (mitcad#7196, docs/wings.md "Section
//! edits"): one function on a definition whose values are inputs, so that a
//! panel's unsaved definition and a stored wing are edited alike. What an
//! edit does not change stays as it was given. A copied value takes the
//! formula, not the parameter that has it: the copy gets a parameter of its
//! own.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use mitcad_model_base::internal::ids::string_serde;
use mitcad_model_base::internal::values::split_named;
use mitcad_wing::{ChordLaw, SplitStation, StationPlace, Wing};

use super::panel::{NO_SPAN, QUARTER};
use super::{
    ChordDistribution, PanelTransition, SectionId, SectionProfile, TrailingEdge, WingDef,
    WingSection,
};
use crate::expr::{
    Expr, ParamSpec, Unit, format_number_exact, format_value, is_valid_name, value_to_expression,
    with_decimal_points,
};
use crate::features::{ValueInput, slot_label};
use crate::ids::FeatureUid;
use crate::parameters::{Parameters, slot_unit};
use crate::ratio::{is_ratio_slot, ratio_input};
use crate::sketch::airfoil::AirfoilProfile;
use names::{Change, factor, keep_uses, settle};

mod names;

pub use names::Stored;

/// The decimals of a value an edit works out, in the unit it is shown in.
const DECIMALS: usize = 10;

/// A station: the root or the outer end of a section's panel; `root` or
/// `p2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StationId {
    Root,
    Section(SectionId),
}

impl fmt::Display for StationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Root => f.write_str("root"),
            Self::Section(id) => id.fmt(f),
        }
    }
}

impl FromStr for StationId {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        if text == "root" {
            return Ok(Self::Root);
        }
        text.parse().map(Self::Section)
    }
}

string_serde!(StationId, "a wing's station like \"root\" or \"p2\"");

/// An edit of the sections of a wing.
#[derive(Debug, Clone, PartialEq)]
pub enum SectionEdit {
    /// A section outside the last one, going on as that one does.
    Add,
    /// A section before `section`, at half its span: the shape stays.
    Insert {
        section: SectionId,
    },
    /// The panel in two at `at_ratio` of its span, 0 to 1: the shape stays.
    Split {
        section: SectionId,
        at_ratio: f64,
    },
    Remove {
        section: SectionId,
    },
    /// A copy of the section after it, with inputs of its own.
    Duplicate {
        section: SectionId,
    },
    /// The names; one left out stays, an empty one goes. The root has a
    /// station only: either of the two is its name.
    Rename {
        station: StationId,
        name: Option<String>,
        station_name: Option<String>,
    },
    /// To the place `to` in the order, 0 at the root.
    Move {
        section: SectionId,
        to: usize,
    },
    /// A profile of its own with the values of another station's.
    CopyProfile {
        section: SectionId,
        from: StationId,
    },
    /// That of the station before it, or with `root` the root's.
    ResetProfile {
        section: SectionId,
        root: bool,
    },
}

/// An edited definition.
#[derive(Debug, Clone, PartialEq)]
pub struct Edited {
    pub def: WingDef<ValueInput>,
    /// The section to go on with: the new one, the one edited, or the
    /// neighbor of one that was removed.
    pub section: StationId,
}

/// Reads the inputs of a definition.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    pub parameters: &'a Parameters,
    /// The wing that has the definition: its parameters are the values' own.
    pub owner: Option<FeatureUid>,
    /// That wing's own parameters. Left out, an edit does not know what else
    /// uses them; what only reads values needs none.
    pub stored: Option<&'a Stored>,
}

impl Inputs<'_> {
    /// What an input says without the name it gives its parameter, a
    /// percentage as its fraction.
    fn plain(slot: &str, input: &ValueInput) -> Result<ValueInput, String> {
        let ValueInput::Name(text) = input else {
            return Ok(input.clone());
        };
        let text = split_named(text).map_or(text.trim(), |(_, value)| value);
        if is_ratio_slot(slot)
            && let Some(number) = ratio_input(text).map_err(|e| said(slot, e))?
        {
            return Ok(number);
        }
        Ok(ValueInput::Name(text.to_owned()))
    }

    /// The unit a slot's plain numbers have, as the model reads them.
    fn unit(&self, slot: &str) -> Unit {
        match slot_unit(slot) {
            Unit::MM => Unit::of_length(self.parameters.context().default_length_unit),
            unit => unit,
        }
    }

    fn evaluated(&self, slot: &str, text: &str) -> Result<f64, String> {
        self.parameters
            .table()
            .evaluate(&with_decimal_points(text), self.unit(slot))
            .map(|quantity| quantity.value)
            .map_err(|e| said(slot, e))
    }

    /// An input's value in millimetres, radians or as a fraction.
    pub fn value(&self, slot: &str, input: &ValueInput) -> Result<f64, String> {
        let value = match Self::plain(slot, input)? {
            ValueInput::Number(number) => number,
            ValueInput::Name(text) => self.evaluated(slot, &text)?,
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err(said(slot, "the value must be a finite number"))
        }
    }

    /// A definition's values.
    pub fn values(&self, def: &WingDef<ValueInput>) -> Result<WingDef<f64>, String> {
        def.map_params(&mut |slot, input| self.value(slot, input))
    }

    /// A value as an input.
    fn number(&self, slot: &str, value: f64) -> ValueInput {
        ValueInput::Name(format_value(value, self.unit(slot), DECIMALS))
    }

    /// The formula of an input without its name; for a parameter of the
    /// wing's own the parameter's.
    fn formula(&self, slot: &str, text: &str) -> String {
        let Some(own) = self.own(text).and_then(|id| self.parameters.get(id)) else {
            return text.to_owned();
        };
        // Its bare numbers may have a unit that the design's are no longer
        // in: then the value itself.
        let same = self
            .evaluated(slot, own.expression())
            .is_ok_and(|value| (value - own.value()).abs() <= 1e-9 * own.value().abs().max(1.0));
        if same {
            own.expression().to_owned()
        } else {
            format_value(own.value(), self.unit(slot), DECIMALS)
        }
    }

    /// The input for a slot of its own.
    fn copied(&self, slot: &str, input: &ValueInput) -> ValueInput {
        match input {
            ValueInput::Name(text) => {
                let text = split_named(text).map_or(text.trim(), |(_, value)| value);
                ValueInput::Name(self.formula(slot, text))
            }
            number @ ValueInput::Number(_) => number.clone(),
        }
    }

    /// `share` of the input, as a formula when it is one.
    fn share_of(&self, slot: &str, input: &ValueInput, share: f64) -> Result<ValueInput, String> {
        let text = match Self::plain(slot, input)? {
            ValueInput::Number(number) => return Ok(self.number(slot, number * share)),
            ValueInput::Name(text) => self.formula(slot, &text),
        };
        if is_literal(&text) {
            return Ok(self.number(slot, self.evaluated(slot, &text)? * share));
        }
        let share = factor(share);
        Ok(ValueInput::Name(if is_valid_name(&text) {
            format!("{text} * {share}")
        } else {
            format!("({text}) * {share}")
        }))
    }

    /// `share` of a ratio as a term of a formula, a plain number worked
    /// out; and whether it is one. None for nothing.
    fn term(
        &self,
        slot: &str,
        input: &ValueInput,
        share: f64,
    ) -> Result<(Option<String>, bool), String> {
        let text = match Self::plain(slot, input)? {
            ValueInput::Number(number) => format_number_exact(number),
            ValueInput::Name(text) => self.formula(slot, &text),
        };
        if is_literal(&text) {
            let part = self.evaluated(slot, &text)? * share;
            return Ok(((part != 0.0).then(|| factor(part)), true));
        }
        let share = factor(share);
        let term = if is_valid_name(&text) {
            format!("{text} * {share}")
        } else {
            format!("({text}) * {share}")
        };
        Ok((Some(term), false))
    }

    /// Whether two inputs of the slot have the same value.
    fn agree(&self, slot: &str, a: &ValueInput, b: &ValueInput) -> Result<bool, String> {
        Ok((self.value(slot, a)? - self.value(slot, b)?).abs() <= 1e-12)
    }
}

/// Adds the parameters that the definition names itself (`RootChord = 300
/// mm`, which another field may use) to a copy of the design's, for its
/// values before it is a feature. One that cannot be made is left out: the
/// value that uses it then says so.
pub fn give_names(parameters: &mut Parameters, def: &WingDef<ValueInput>) {
    let _ = def.map_params(&mut |slot, input| give_name(parameters, slot, input));
}

/// [`give_names`] of one value.
pub fn give_name(
    parameters: &mut Parameters,
    slot: &str,
    input: &ValueInput,
) -> Result<(), String> {
    let ValueInput::Name(text) = input else {
        return Ok(());
    };
    let Some((name, _)) = split_named(text) else {
        return Ok(());
    };
    let unit = Inputs {
        parameters,
        owner: None,
        stored: None,
    }
    .unit(slot);
    let expression = match Inputs::plain(slot, input)? {
        ValueInput::Number(number) => value_to_expression(number, unit),
        ValueInput::Name(text) => text,
    };
    let _ = match parameters.find(name) {
        Some(id) => parameters.set_expression(id, &expression).map(|_| ()),
        None => parameters
            .add(ParamSpec::model(name, &expression, unit), None)
            .map(|_| ()),
    };
    Ok(())
}

fn said(slot: &str, error: impl fmt::Display) -> String {
    format!("{}: {error}", slot_label(slot))
}

/// Whether an expression is a number with or without a unit.
fn is_literal(text: &str) -> bool {
    let text = text.trim();
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    !digits.contains(['+', '-', '*', '/', '^', '('])
        && Expr::parse(&with_decimal_points(text)).is_ok_and(|e| e.references().is_empty())
}

/// `name = value` with the name `input` gives its parameter, if it does.
fn with_name_of(input: &ValueInput, value: ValueInput) -> ValueInput {
    match (input, value) {
        (ValueInput::Name(before), ValueInput::Name(text)) => {
            ValueInput::Name(match split_named(before) {
                Some((name, _)) => format!("{name} = {text}"),
                None => text,
            })
        }
        (_, value) => value,
    }
}

/// A name as it is kept: without one the section has its default.
fn kept_name(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

impl WingDef<ValueInput> {
    /// The fields of a single panel as the section `p1`, whose values have
    /// the same slots.
    fn with_sections(&self) -> Result<Self, String> {
        let sections = self.all_sections().ok_or(NO_SPAN)?;
        Ok(Self {
            span: None,
            tip_chord: None,
            sweep_angle: None,
            dihedral_angle: None,
            twist_angle: None,
            tip_profile: None,
            sections,
            ..self.clone()
        })
    }

    fn place_of(&self, id: SectionId) -> Result<usize, String> {
        self.sections
            .iter()
            .position(|section| section.id == id)
            .ok_or_else(|| format!("the wing has no section {id}"))
    }

    /// An id no section has: above all of them, so that a new section does
    /// not take the names of one that was removed as long as there is one.
    fn new_id(&self) -> Result<SectionId, String> {
        let highest = self.sections.iter().map(|s| s.id.number()).max();
        SectionId::new(highest.unwrap_or(0) + 1)
            .or_else(|| {
                (1..=SectionId::MAX)
                    .filter_map(SectionId::new)
                    .find(|id| self.sections.iter().all(|section| section.id != *id))
            })
            .ok_or_else(|| format!("a wing has at most {} sections", SectionId::MAX))
    }

    /// The profile of the station outside the first `count` sections, for a
    /// section that has it as its own choice: `Root` or an own copy.
    fn chosen_profile(
        &self,
        count: usize,
        inputs: &Inputs<'_>,
    ) -> Result<SectionProfile<ValueInput>, String> {
        for section in self.sections[..count].iter().rev() {
            match &section.profile {
                SectionProfile::Previous => {}
                SectionProfile::Root => break,
                SectionProfile::Own(profile) => return own_profile(profile, inputs),
            }
        }
        Ok(SectionProfile::Root)
    }
}

/// A copy of a profile with inputs of its own.
fn own_profile(
    profile: &AirfoilProfile<ValueInput>,
    inputs: &Inputs<'_>,
) -> Result<SectionProfile<ValueInput>, String> {
    let copy = &mut |slot: &str, input: &ValueInput| Ok::<_, String>(inputs.copied(slot, input));
    let profile = profile.map_params("profile", copy)?;
    Ok(SectionProfile::Own(Box::new(profile)))
}

/// A section's values for another one, `id`, without its names.
fn copy(
    section: &WingSection<ValueInput>,
    id: SectionId,
    inputs: &Inputs<'_>,
) -> Result<WingSection<ValueInput>, String> {
    let copy = &mut |slot: &str, input: &ValueInput| Ok::<_, String>(inputs.copied(slot, input));
    Ok(WingSection {
        id,
        name: None,
        station_name: None,
        ..section.map_params(copy)?
    })
}

/// The two ratios of an elliptical distribution, when they are given.
const START: &str = "chord_distribution.start_ratio";
const END: &str = "chord_distribution.end_ratio";

/// The part of the ellipse that a section names for its panel.
fn given_arc(section: &WingSection<ValueInput>) -> Option<[&ValueInput; 2]> {
    match &section.chord_distribution {
        ChordDistribution::Elliptical {
            start_ratio: Some(start),
            end_ratio: Some(end),
        } => Some([start, end]),
        _ => None,
    }
}

/// The chord distributions of a panel's two parts, split at `share`: the
/// outer part of the ellipse starts where the inner one ends. A formula for
/// one of the ratios gives a formula for that place.
fn split_law(
    outer: &WingSection<ValueInput>,
    share: f64,
    there: &SplitStation,
    inputs: &Inputs<'_>,
) -> Result<[ChordDistribution<ValueInput>; 2], String> {
    if matches!(outer.chord_distribution, ChordDistribution::Linear) {
        return Ok([ChordDistribution::Linear, ChordDistribution::Linear]);
    }
    let [[from, middle], [_, to]] = there.arcs.ok_or(SPLIT_CHANGES)?;
    let part = |start: ValueInput, end: ValueInput| ChordDistribution::Elliptical {
        start_ratio: Some(start),
        end_ratio: Some(end),
    };
    // With all its digits: a value that uses it by a name keeps its own.
    let number = |ratio: f64| ValueInput::Name(factor(ratio));
    let Some([start, end]) = given_arc(outer) else {
        return Ok([
            part(number(from), number(middle)),
            part(number(middle), number(to)),
        ]);
    };
    let (first, plain_start) = inputs.term(START, start, 1.0 - share)?;
    let (second, plain_end) = inputs.term(END, end, share)?;
    let middle = match (first, second) {
        _ if plain_start && plain_end => number(middle),
        (Some(first), Some(second)) => ValueInput::Name(format!("{first} + {second}")),
        (Some(one), None) | (None, Some(one)) => ValueInput::Name(one),
        (None, None) => number(0.0),
    };
    Ok([
        part(inputs.copied(START, start), middle.clone()),
        part(with_name_of(start, middle), end.clone()),
    ])
}

/// What the start of the panel's part of the ellipse was, for the values
/// that use it by a name: a split moves it outwards.
fn start_change(
    outer: &WingSection<ValueInput>,
    share: f64,
    inputs: &Inputs<'_>,
) -> Result<Vec<Change>, String> {
    let Some([start, end]) = given_arc(outer) else {
        return Ok(Vec::new());
    };
    let slot = WingSection::<ValueInput>::slot(outer.id, START);
    if let Some(name) = inputs.used_outside(&slot, start) {
        return Err(format!(
            "the start ratio of this panel's chord distribution is the parameter “{name}”, which \
             is used outside this wing too, and a split would change it there: make a user \
             parameter with its value, use that one in both places, then split the panel"
        ));
    }
    let names = inputs.names_in(&slot, start);
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let rest = factor(1.0 - share);
    let (moved, _) = inputs.term(END, end, share)?;
    let changes = names.into_iter().map(|name| {
        let was = match &moved {
            Some(moved) => format!("({name} - {moved}) / {rest}"),
            None => format!("{name} / {rest}"),
        };
        Change { name, was }
    });
    Ok(changes.collect())
}

/// The parameters that a split makes smaller, or why it must not: something
/// outside the wing would change with one.
fn split_changes(
    outer: &WingSection<ValueInput>,
    share: f64,
    inputs: &Inputs<'_>,
) -> Result<Vec<Change>, String> {
    let rest = factor(1.0 - share);
    // First: what it was can use the span or the twist itself.
    let mut changes = start_change(outer, share, inputs)?;
    let values = [
        ("span", Some(&outer.span)),
        ("twist_angle", outer.twist_angle.as_ref()),
    ];
    for (field, input) in values {
        let Some(input) = input else { continue };
        let slot = WingSection::<ValueInput>::slot(outer.id, field);
        if let Some(name) = inputs.used_outside(&slot, input) {
            return Err(if field == "span" {
                format!(
                    "the span of this panel is the parameter “{name}”, which is used outside this \
                     wing too, and a split would make it smaller there: make a user parameter \
                     with its value, use that one in both places, then split the panel"
                )
            } else {
                format!(
                    "the twist of this panel is the parameter “{name}”, which is used outside \
                     this wing too, and a split would make it smaller there: make a user \
                     parameter with its value, use that one in both places, then split the panel"
                )
            });
        }
        let names = inputs.names_in(&slot, input);
        changes.extend(names.into_iter().map(|name| Change {
            was: format!("{name} / {rest}"),
            name,
        }));
    }
    Ok(changes)
}

const SPLIT_CHANGES: &str = "the split would change another value of this wing, which uses the \
                             span, the twist or the chord distribution of the panel in a way that \
                             cannot be followed: give that value a number of its own first";

/// Whether a split left the wing as it was: every value but those that it
/// divides, every station, the new one where the wing had `there`, and the
/// two parts' places on the panel's ellipse.
fn check_split(
    [before, after]: [&WingDef<f64>; 2],
    wing: &Wing,
    place: usize,
    there: &SplitStation,
) -> Result<(), String> {
    const SHARE: f64 = 1e-10;
    let near = |a: f64, b: f64, size: f64| (a - b).abs() <= SHARE * size.max(1.0);
    let collected = |def: &WingDef<f64>| {
        let mut all = BTreeMap::new();
        let _ = def.map_params(&mut |slot, value: &f64| {
            all.insert(slot.to_owned(), *value);
            Ok::<(), String>(())
        });
        all
    };
    let id = after.sections[place + 1].id;
    let divided = ["span", "twist_angle", START].map(|field| WingSection::<f64>::slot(id, field));
    let (values, now) = (collected(before), collected(after));
    let kept = values.iter().all(|(slot, value)| {
        divided.contains(slot)
            || now
                .get(slot)
                .is_none_or(|now| near(*value, *now, value.abs()))
    });
    let split = Wing::new(&after.spec()?)?;
    let size = wing.stations().iter().map(|s| s.chord);
    let size = 10.0 * size.fold(wing.half_span(), f64::max);
    let same = |a: &StationPlace, b: &StationPlace| {
        [(a.x, b.x), (a.y, b.y), (a.z, b.z), (a.chord, b.chord)]
            .iter()
            .all(|(a, b)| near(*a, *b, size))
            && near(a.incidence, b.incidence, 1.0)
            && near(a.pivot_ratio, b.pivot_ratio, 1.0)
    };
    let arcs = there.arcs;
    let mut stations = split.stations().to_vec();
    let new = stations.remove(place + 1);
    let there = StationPlace {
        chord: there.chord,
        incidence: there.incidence,
        pivot_ratio: there.pivot_ratio,
        ..new
    };
    let stay = stations.len() == wing.stations().len()
        && stations
            .iter()
            .zip(wing.stations())
            .all(|(a, b)| same(a, b));
    let parts = [place, place + 1].map(|i| match split.spec().panels[i].chord_law {
        ChordLaw::Linear | ChordLaw::Joined(_) => None,
        ChordLaw::Elliptical { arc } => arc,
    });
    let bent = match arcs {
        None => parts == [None; 2],
        Some(arcs) => parts.iter().zip(arcs).all(|(part, arc)| {
            part.is_some_and(|part| part.iter().zip(arc).all(|(a, b)| near(*a, b, 1.0)))
        }),
    };
    if kept && stay && same(&new, &there) && bent {
        Ok(())
    } else {
        Err(SPLIT_CHANGES.to_owned())
    }
}

/// The panel `place` in two at `share` of its span. The new station has
/// what the wing has there, so that the shape stays; the inner part is the
/// new section, the outer one keeps its id, names and parameters. What
/// uses the span or the twist by a name goes on having the value it had.
fn split(
    def: &mut WingDef<ValueInput>,
    place: usize,
    share: f64,
    inputs: &Inputs<'_>,
) -> Result<SectionId, String> {
    if !(share > 0.0 && share < 1.0) {
        return Err(
            "a panel is split between its ends: at more than 0 % and less than 100 % of its span"
                .to_owned(),
        );
    }
    let start = def.clone();
    let parameters = inputs.with_values_of(&start);
    let known = Inputs {
        parameters: &parameters,
        ..*inputs
    };
    let values = known.values(&start)?;
    let wing = Wing::new(&values.spec()?)?;
    let there = wing.split_values(place, share)?;
    let rest = 1.0 - share;
    let changes = split_changes(&start.sections[place], share, inputs)?;
    let asked = inputs;
    let inputs = &known;
    let id = def.new_id()?;
    let outer = &def.sections[place];
    let [inner_law, outer_law] = split_law(outer, share, &there, inputs)?;
    let copied = |field: &str, input: &Option<ValueInput>| {
        input.as_ref().map(|input| inputs.copied(field, input))
    };
    let mut inner = WingSection {
        sweep_angle: copied("sweep_angle", &outer.sweep_angle),
        sweep_reference_ratio: copied("sweep_reference_ratio", &outer.sweep_reference_ratio),
        dihedral_angle: copied("dihedral_angle", &outer.dihedral_angle),
        // Left out: the same along the panel, which goes on being so.
        chord: outer
            .chord
            .as_ref()
            .map(|_| inputs.number("chord", there.chord)),
        incidence_angle: outer
            .incidence_angle
            .as_ref()
            .map(|_| inputs.number("incidence_angle", there.incidence)),
        twist_angle: outer
            .twist_angle
            .as_ref()
            .map(|twist| inputs.share_of("twist_angle", twist, share))
            .transpose()?,
        trailing_edge: outer
            .trailing_edge
            .as_ref()
            .map(|edge| {
                edge.map_params("trailing_edge", &mut |slot, input| {
                    Ok::<_, String>(inputs.copied(slot, input))
                })
            })
            .transpose()?,
        chord_distribution: inner_law,
        ..WingSection::new(id, inputs.share_of("span", &outer.span, share)?)
    };
    // The axis of the station before, of the wing when that names none.
    let slot = "twist_axis_ratio";
    let quarter = ValueInput::Number(QUARTER);
    let wing_axis = def.twist_axis_ratio.as_ref().unwrap_or(&quarter);
    let before = place
        .checked_sub(1)
        .and_then(|i| def.sections[i].twist_axis_ratio.as_ref())
        .unwrap_or(wing_axis);
    let after = outer.twist_axis_ratio.as_ref().unwrap_or(wing_axis);
    inner.twist_axis_ratio = if inputs.agree(slot, before, after)? {
        copied(slot, &outer.twist_axis_ratio)
    } else {
        Some(inputs.number(slot, there.pivot_ratio))
    };
    let mut outer = outer.clone();
    outer.chord_distribution = outer_law;
    if let Some(blend) = &there.profile {
        // The outer end's profile is no longer that of the station before.
        if matches!(outer.profile, SectionProfile::Previous) {
            outer.profile = def.chosen_profile(place, inputs)?;
        }
        inner.profile = SectionProfile::Own(Box::new(AirfoilProfile::File(blend.clone())));
        // The blend ends as the wing does there.
        inner.trailing_edge = (!def.trailing_edge.is_standard()).then_some(TrailingEdge::Standard);
    }
    outer.span = with_name_of(&outer.span, inputs.share_of("span", &outer.span, rest)?);
    outer.twist_angle = outer
        .twist_angle
        .as_ref()
        .map(|twist| {
            inputs
                .share_of("twist_angle", twist, rest)
                .map(|value| with_name_of(twist, value))
        })
        .transpose()?;
    def.sections[place] = outer;
    def.sections.insert(place, inner);
    keep_uses(def, &changes, inputs)?;
    settle(&start, def, asked)?;
    let parameters = asked.with_values_of(def);
    let after = Inputs {
        parameters: &parameters,
        ..*asked
    }
    .values(def)
    .map_err(|_| SPLIT_CHANGES.to_owned())?;
    check_split([&values, &after], &wing, place, &there)?;
    Ok(id)
}

/// Without the section `place`. The one after it, where it followed this
/// one's profile or chord, takes them over with their inputs: no section
/// that stays changes its own shape or size. (A trailing edge that is left
/// out is the wing's, not that of the section before.)
fn remove(def: &mut WingDef<ValueInput>, place: usize, inputs: &Inputs<'_>) -> Result<(), String> {
    let removed = def.sections.remove(place);
    let take = &mut |_: &str, input: &ValueInput| Ok::<_, String>(inputs.taken_over(input));
    let Some(next) = def.sections.get_mut(place) else {
        return Ok(());
    };
    if matches!(next.profile, SectionProfile::Previous) {
        next.profile = match removed.profile {
            SectionProfile::Own(profile) => {
                SectionProfile::Own(Box::new(profile.map_params("profile", take)?))
            }
            followed => followed,
        };
    }
    if next.chord.is_none() {
        next.chord = removed.chord.map(|chord| inputs.taken_over(&chord));
    }
    Ok(())
}

/// Where each section has its profile and its chord from: a section with
/// one of its own, or None for the root.
fn origins(sections: &[WingSection<ValueInput>]) -> BTreeMap<SectionId, [Option<SectionId>; 2]> {
    let mut before = [None; 2];
    let mut origins = BTreeMap::new();
    for section in sections {
        match section.profile {
            SectionProfile::Previous => {}
            SectionProfile::Root => before[0] = None,
            SectionProfile::Own(_) => before[0] = Some(section.id),
        }
        if section.chord.is_some() {
            before[1] = Some(section.id);
        }
        origins.insert(section.id, before);
    }
    origins
}

/// The section `place` at `to`. One that would now follow another station
/// than it did gets the profile or the chord it had as its own: every
/// section keeps its shape and size.
fn move_section(
    def: &mut WingDef<ValueInput>,
    place: usize,
    to: usize,
    inputs: &Inputs<'_>,
) -> Result<(), String> {
    let start = def.sections.clone();
    let had = origins(&start);
    let source = |id: SectionId| start.iter().find(|section| section.id == id);
    let moved = def.sections.remove(place);
    def.sections.insert(to, moved);
    let mut before = [None; 2];
    for section in &mut def.sections {
        let from = had.get(&section.id).copied().unwrap_or_default();
        if matches!(section.profile, SectionProfile::Previous) && from[0] != before[0] {
            section.profile = match from[0].and_then(source).map(|s| &s.profile) {
                Some(SectionProfile::Own(profile)) => own_profile(profile, inputs)?,
                _ => SectionProfile::Root,
            };
        }
        if section.chord.is_none() && from[1] != before[1] {
            let chord = from[1].and_then(source).and_then(|s| s.chord.as_ref());
            section.chord = Some(match chord {
                Some(chord) => inputs.copied("chord", chord),
                None => inputs.copied("root_chord", &def.root_chord),
            });
        }
        before = from;
    }
    Ok(())
}

/// The definition with the edit made. The definition given is not changed,
/// and neither are the values the edit does not touch.
pub fn apply(
    def: &WingDef<ValueInput>,
    edit: &SectionEdit,
    inputs: &Inputs<'_>,
) -> Result<Edited, String> {
    let mut def = match edit {
        // The root's name needs no sections.
        SectionEdit::Rename {
            station: StationId::Root,
            ..
        } => def.clone(),
        _ => def.with_sections()?,
    };
    let start = def.clone();
    let section = match edit {
        SectionEdit::Add => {
            let last = def.sections.last().ok_or(NO_SPAN)?;
            let id = def.new_id()?;
            let section = WingSection {
                // Left out they are the last station's, and follow it.
                chord: None,
                profile: SectionProfile::Previous,
                // The chord is the same along it.
                chord_distribution: ChordDistribution::Linear,
                transition: PanelTransition::Break,
                ..copy(last, id, inputs)?
            };
            def.sections.push(section);
            StationId::Section(id)
        }
        SectionEdit::Insert { section } => {
            let place = def.place_of(*section)?;
            StationId::Section(split(&mut def, place, 0.5, inputs)?)
        }
        SectionEdit::Split { section, at_ratio } => {
            let place = def.place_of(*section)?;
            StationId::Section(split(&mut def, place, *at_ratio, inputs)?)
        }
        SectionEdit::Remove { section } => {
            let place = def.place_of(*section)?;
            if def.sections.len() == 1 {
                return Err("a wing has one panel or more: its last one stays".to_owned());
            }
            remove(&mut def, place, inputs)?;
            StationId::Section(def.sections[place.min(def.sections.len() - 1)].id)
        }
        SectionEdit::Duplicate { section } => {
            let place = def.place_of(*section)?;
            let id = def.new_id()?;
            let section = copy(&def.sections[place], id, inputs)?;
            def.sections.insert(place + 1, section);
            StationId::Section(id)
        }
        SectionEdit::Rename {
            station,
            name,
            station_name,
        } => {
            if name.is_none() && station_name.is_none() {
                return Err("give the panel's name or the station's".to_owned());
            }
            match station {
                StationId::Root => {
                    let given = station_name.as_deref().or(name.as_deref());
                    def.root_name = given.and_then(kept_name);
                }
                StationId::Section(id) => {
                    let place = def.place_of(*id)?;
                    let section = &mut def.sections[place];
                    if let Some(name) = name {
                        section.name = kept_name(name);
                    }
                    if let Some(name) = station_name {
                        section.station_name = kept_name(name);
                    }
                }
            }
            *station
        }
        SectionEdit::Move { section, to } => {
            let place = def.place_of(*section)?;
            if *to >= def.sections.len() {
                return Err("the wing has no such place for a section".to_owned());
            }
            move_section(&mut def, place, *to, inputs)?;
            StationId::Section(*section)
        }
        SectionEdit::CopyProfile { section, from } => {
            let place = def.place_of(*section)?;
            let count = match from {
                StationId::Root => 0,
                StationId::Section(id) => def.place_of(*id)? + 1,
            };
            let profile = match def.chosen_profile(count, inputs)? {
                own @ SectionProfile::Own(_) => own,
                _ => own_profile(&def.root_profile, inputs)?,
            };
            def.sections[place].profile = profile;
            StationId::Section(*section)
        }
        SectionEdit::ResetProfile { section, root } => {
            let place = def.place_of(*section)?;
            def.sections[place].profile = if *root {
                SectionProfile::Root
            } else {
                SectionProfile::Previous
            };
            StationId::Section(*section)
        }
    };
    // (A split has done so before it looked at the result.)
    if !matches!(edit, SectionEdit::Insert { .. } | SectionEdit::Split { .. }) {
        settle(&start, &mut def, inputs)?;
    }
    Ok(Edited { def, section })
}

#[cfg(test)]
mod tests;
