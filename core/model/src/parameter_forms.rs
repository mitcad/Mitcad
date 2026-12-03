// SPDX-License-Identifier: MIT
//! Parameter forms (mitcad#2691, `docs/parameter-forms.md`): what a form
//! shows of a design's user parameters. A user parameter is **published**
//! when it is on the form; a published parameter is a **field** with a
//! label, help, a widget, labels and pictures of its values and a condition
//! it is shown under, and it may have a **formula**, the default its
//! expression goes back to. Parameter groups are the form's sections, with
//! their own label, help, icon, start state, condition, published flag and
//! order of their parameters.
//!
//! The properties are data of the design, organization only: none of them
//! changes a value (a formula only when it is put back as the expression).
//! The type of a parameter is a limit of the expression table
//! ([`crate::expr::ParamType`]), as it changes values; the rest is here.
//! The commands are the document's (`document/parameter_forms.rs`).

use std::collections::BTreeMap;

use crate::expr::{ParamType, with_decimal_points};
use crate::parameters::ParamId;

/// The control a form gives a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Widget {
    /// A text or number field.
    Field,
    /// A slider between the minimum and the maximum.
    Slider,
    /// A check box, for a boolean.
    Checkbox,
    /// A drop-down of the allowed values, for a choice.
    Dropdown,
    /// The allowed values shown as pictures, for a choice.
    Pictures,
}

impl Widget {
    /// Every widget, in the order the documents list them.
    pub const ALL: [Self; 5] = [
        Self::Field,
        Self::Slider,
        Self::Checkbox,
        Self::Dropdown,
        Self::Pictures,
    ];

    /// Its name in commands, queries and the design file.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Field => "field",
            Self::Slider => "slider",
            Self::Checkbox => "checkbox",
            Self::Dropdown => "dropdown",
            Self::Pictures => "pictures",
        }
    }

    /// The widget of a name ([`Widget::as_str`]); None for another text.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.as_str() == text.trim())
    }

    /// The widget a field of a type has when none is set.
    pub const fn default_for(value_type: ParamType) -> Self {
        match value_type {
            ParamType::Boolean => Self::Checkbox,
            ParamType::Choice => Self::Dropdown,
            ParamType::Number | ParamType::Integer | ParamType::Text => Self::Field,
        }
    }

    /// Whether the widget fits a field of `value_type` (`ranged`: it has a
    /// minimum and a maximum); else why not, in words.
    pub fn check(self, value_type: ParamType, ranged: bool) -> Result<(), String> {
        let number = matches!(value_type, ParamType::Number | ParamType::Integer);
        match self {
            Self::Field => Ok(()),
            Self::Slider if !number => Err(format!(
                "a slider is for a number, and this is {}",
                value_type.with_article()
            )),
            Self::Slider if !ranged => Err("a slider needs a minimum and a maximum".to_owned()),
            Self::Checkbox if value_type != ParamType::Boolean => Err(format!(
                "a check box is for a boolean, and this is {}",
                value_type.with_article()
            )),
            Self::Dropdown | Self::Pictures if value_type != ParamType::Choice => Err(format!(
                "{} is for a choice, and this is {}",
                if self == Self::Dropdown {
                    "a drop-down"
                } else {
                    "pictures"
                },
                value_type.with_article()
            )),
            _ => Ok(()),
        }
    }
}

/// The form properties of a user parameter (mitcad#2691); each is optional,
/// and a parameter without any has no entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldProperties {
    /// On the form (`true`), not (`false`), or as its group (None).
    pub published: Option<bool>,
    /// The name the form shows; empty: the name with `_` as spaces.
    pub label: String,
    /// A sentence or two of help.
    pub help: String,
    /// The control; None: its type's default ([`Widget::default_for`]).
    pub widget: Option<Widget>,
    /// A label per allowed value, keyed by the value's expression as
    /// written in `values` (`'flat'`).
    pub value_labels: BTreeMap<String, String>,
    /// A picture per allowed value, keyed like `value_labels`: an image
    /// file beside the design (a relative path) or an icon name of the app.
    pub value_pictures: BTreeMap<String, String>,
    /// A condition: the field is shown only while it holds; empty: always.
    pub visible_when: String,
    /// The default expression of a driven default; empty: none.
    pub formula: String,
    /// Kept per occurrence of an inserted component of the design
    /// (`docs/parameter-forms.md`, "Per-occurrence options"): each
    /// occurrence may have its own value (a label's text) without a
    /// component of its own to the user.
    pub per_occurrence: bool,
}

impl FieldProperties {
    /// Whether nothing is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Its expressions that are set: `visible_when` and `formula`.
    pub fn expressions(&self) -> impl Iterator<Item = &str> {
        [self.visible_when.as_str(), self.formula.as_str()]
            .into_iter()
            .filter(|text| !text.is_empty())
    }

    /// Runs `edit` on each of its expressions that is set.
    pub fn edit_expressions(&mut self, mut edit: impl FnMut(&mut String)) {
        for text in [&mut self.visible_when, &mut self.formula] {
            if !text.is_empty() {
                edit(text);
            }
        }
    }
}

/// The form properties of a parameter group (mitcad#2691): its section.
/// The top level (`""`) has only an `order`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupProperties {
    /// The section's title; empty: the group's own name.
    pub label: String,
    /// A sentence shown under the title.
    pub help: String,
    /// An icon name of the app's icon set.
    pub icon: String,
    /// The section starts collapsed.
    pub collapsed: bool,
    /// A condition: the section is shown only while it holds.
    pub visible_when: String,
    /// Its parameters are published (`true`), not (`false`), or as its
    /// parent group (None).
    pub published: Option<bool>,
    /// The group's own parameters in form order; those not listed follow
    /// in the order they were made.
    pub order: Vec<ParamId>,
}

impl GroupProperties {
    /// Whether nothing is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The label a field or a section shows without one of its own: the name
/// with `_` as spaces (`Wall_thickness` is `Wall thickness`).
pub fn default_label(name: &str) -> String {
    name.replace('_', " ")
}

/// An expression as kept: trimmed, with decimal points.
pub fn kept_expression(text: &str) -> String {
    with_decimal_points(text.trim()).into_owned()
}

/// Whether a parameter whose expression is `expression` is by its
/// `formula`: the formula is set and the expression is the same text.
pub fn is_by_formula(expression: &str, formula: &str) -> bool {
    !formula.is_empty() && kept_expression(expression) == kept_expression(formula)
}

/// `ids` in form order: those `order` lists first, in its order, then the
/// others in their own order.
pub fn ordered(ids: &[ParamId], order: &[ParamId]) -> Vec<ParamId> {
    let mut out: Vec<ParamId> = Vec::with_capacity(ids.len());
    for id in order.iter().chain(ids) {
        if ids.contains(id) && !out.contains(id) {
            out.push(*id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(raw: u32) -> ParamId {
        ParamId::from_raw(raw)
    }

    #[test]
    fn widgets_have_names_and_defaults() {
        for w in Widget::ALL {
            assert_eq!(Widget::parse(w.as_str()), Some(w));
        }
        assert_eq!(Widget::parse("combo"), None);
        assert_eq!(Widget::default_for(ParamType::Boolean), Widget::Checkbox);
        assert_eq!(Widget::default_for(ParamType::Choice), Widget::Dropdown);
        assert_eq!(Widget::default_for(ParamType::Integer), Widget::Field);
        assert_eq!(Widget::default_for(ParamType::Text), Widget::Field);
    }

    #[test]
    fn a_widget_that_does_not_fit_says_why() {
        assert!(Widget::Slider.check(ParamType::Integer, true).is_ok());
        assert_eq!(
            Widget::Slider.check(ParamType::Number, false).unwrap_err(),
            "a slider needs a minimum and a maximum"
        );
        assert_eq!(
            Widget::Checkbox
                .check(ParamType::Integer, true)
                .unwrap_err(),
            "a check box is for a boolean, and this is an integer"
        );
        assert_eq!(
            Widget::Pictures.check(ParamType::Text, false).unwrap_err(),
            "pictures is for a choice, and this is a text"
        );
        assert!(Widget::Dropdown.check(ParamType::Choice, false).is_ok());
        assert!(Widget::Field.check(ParamType::Boolean, false).is_ok());
    }

    #[test]
    fn labels_formulas_and_order() {
        assert_eq!(default_label("Wall_thickness"), "Wall thickness");
        assert!(is_by_formula(" Width / 2 ", "Width / 2"));
        assert!(is_by_formula("2,5 mm", "2.5 mm"));
        assert!(!is_by_formula("1.2 mm", "if(H > 6; 1.2 mm; 1 mm)"));
        assert!(!is_by_formula("1 mm", ""));
        assert_eq!(
            ordered(&[id(1), id(2), id(3), id(4)], &[id(3), id(9), id(1), id(3)]),
            [id(3), id(1), id(2), id(4)]
        );
        assert_eq!(ordered(&[id(1), id(2)], &[]), [id(1), id(2)]);
    }

    #[test]
    fn properties_know_when_they_are_empty() {
        let mut field = FieldProperties::default();
        assert!(field.is_empty());
        field.visible_when = "Holes".to_owned();
        field.formula = "Width / 10".to_owned();
        assert_eq!(
            field.expressions().collect::<Vec<_>>(),
            ["Holes", "Width / 10"]
        );
        field.edit_expressions(|text| *text = text.replace("Width", "W"));
        assert_eq!(field.formula, "W / 10");
        assert!(GroupProperties::default().is_empty());
    }
}
