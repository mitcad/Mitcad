// SPDX-License-Identifier: MIT
//! A project's part numbering (mitcad#3538): the rules everyone in the
//! project shares (kept in the marker with the other shared settings,
//! [`super::settings::SharedSettings::part_numbering`]) and the part
//! numbers the project's design files store.
//!
//! A number is the project's prefix, the sequence's number with at least
//! `digits` digits and the suffix: `ACME-0012-A`. The sequence's `next`
//! number is kept in the marker too and raised by each reservation
//! ([`PartNumbering::reserve`]), which skips every number already used in
//! the project, so a number is never given twice. The numbers stored in the
//! designs stay as they are when the rules change.
//!
//! What a design stores ([`stored_part_numbers`]) is each owner's own
//! `Part number` (a component's or a body's), never a library's (the
//! `Library` set's, which a part converted to features keeps) nor a linked
//! component's (its file's number, shared by every design that links it).

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::properties::{OwnerProperties, PropertyValue, same_name};

/// The longest prefix or suffix, in characters.
pub const MAX_AFFIX: usize = 32;
/// The bounds of the sequence's digits.
pub const DIGITS: (u32, u32) = (1, 9);
/// The most numbers one reservation gives.
pub const MAX_RESERVED: usize = 10_000;
/// The key of the part number, in any set but the library's.
pub const PART_NUMBER_KEY: &str = "Part number";
/// The set the library's values are kept in (not an own number).
const LIBRARY_SET: &str = "Library";

/// The project's part numbering rules and where its sequence is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartNumbering {
    pub prefix: String,
    pub suffix: String,
    /// The sequence's number has at least these digits (zeros before it).
    pub digits: u32,
    /// The next number of the sequence (1 at first).
    pub next: u64,
}

impl Default for PartNumbering {
    fn default() -> Self {
        Self {
            prefix: String::new(),
            suffix: String::new(),
            digits: 4,
            next: 1,
        }
    }
}

/// A part number as numbers are compared: trimmed, case ignored.
pub fn number_key(number: &str) -> String {
    number.trim().to_lowercase()
}

fn valid_affix(text: &str) -> bool {
    text.chars().count() <= MAX_AFFIX && !text.chars().any(char::is_control) && text.trim() == text
}

impl PartNumbering {
    /// The number `n` of the sequence with the prefix and suffix.
    pub fn format(&self, n: u64) -> String {
        format!(
            "{}{:0width$}{}",
            self.prefix,
            n,
            self.suffix,
            width = self.digits as usize
        )
    }

    /// `{"prefix", "suffix", "digits", "next"}`.
    pub fn to_json(&self) -> Value {
        json!({
            "prefix": self.prefix,
            "suffix": self.suffix,
            "digits": self.digits,
            "next": self.next,
        })
    }

    /// Reads `{"prefix", "suffix", "digits", "next"}`; missing values are
    /// the defaults. A prefix or suffix longer than [`MAX_AFFIX`], with
    /// spaces around it or control characters, digits outside [`DIGITS`]
    /// and a next number below 1 are errors.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let object = value
            .as_object()
            .ok_or("part numbering must be an object with \"prefix\", \"suffix\" and \"digits\"")?;
        let mut numbering = Self::default();
        for (name, target) in [
            ("prefix", &mut numbering.prefix),
            ("suffix", &mut numbering.suffix),
        ] {
            match object.get(name) {
                None | Some(Value::Null) => {}
                Some(Value::String(text)) if valid_affix(text) => *target = text.clone(),
                Some(_) => {
                    return Err(format!(
                        "the {name} of part numbers is text of at most {MAX_AFFIX} characters \
                         without spaces around it"
                    ));
                }
            }
        }
        match object.get("digits") {
            None | Some(Value::Null) => {}
            Some(value) => {
                let digits = value
                    .as_u64()
                    .filter(|d| (u64::from(DIGITS.0)..=u64::from(DIGITS.1)).contains(d))
                    .ok_or(format!(
                        "part numbers have {} to {} digits",
                        DIGITS.0, DIGITS.1
                    ))?;
                numbering.digits = u32::try_from(digits).expect("within u32");
            }
        }
        match object.get("next") {
            None | Some(Value::Null) => {}
            Some(value) => {
                numbering.next = value
                    .as_u64()
                    .filter(|n| *n >= 1)
                    .ok_or("the next part number is a whole number from 1 on")?;
            }
        }
        Ok(numbering)
    }

    /// Gives `count` numbers of the sequence from `next` on, each one that
    /// `used` (keys of [`number_key`]) does not have, and moves `next`
    /// past the last one given. Nothing changes on an error.
    pub fn reserve(
        &mut self,
        count: usize,
        used: &BTreeSet<String>,
    ) -> Result<Vec<String>, String> {
        if count == 0 {
            return Ok(Vec::new());
        }
        if count > MAX_RESERVED {
            return Err(format!(
                "at most {MAX_RESERVED} part numbers are given at once"
            ));
        }
        let mut numbers = Vec::with_capacity(count);
        let mut n = self.next.max(1);
        // Every used number is passed over at most once.
        let limit = n
            .saturating_add(count as u64)
            .saturating_add(used.len() as u64);
        while numbers.len() < count {
            if n >= limit || n == u64::MAX {
                return Err("the part number sequence has no free numbers left".to_owned());
            }
            let number = self.format(n);
            if !used.contains(&number_key(&number)) {
                numbers.push(number);
            }
            n += 1;
        }
        self.next = n;
        Ok(numbers)
    }
}

/// The own part numbers a design file stores (its JSON text): each owner's
/// (`C3`, `F7.b0`, `O2`) `Part number` that is not empty, in a set other
/// than the library's; a linked component's is left out. Nothing for text
/// that is not a design.
pub fn stored_part_numbers(json: &str) -> Vec<(String, String)> {
    let Ok(top) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let linked: BTreeSet<String> = top
        .get("components")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| c.get("link").is_some_and(|link| !link.is_null()))
        .filter_map(|c| c.get("uid").and_then(Value::as_str).map(str::to_owned))
        .collect();
    let mut numbers = Vec::new();
    for entry in top
        .get("properties")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Ok(owner) = serde_json::from_value::<OwnerProperties>(entry.clone()) else {
            continue;
        };
        let id = owner.owner.to_string();
        if linked.contains(&id) {
            continue;
        }
        let number = owner
            .sets
            .iter()
            .filter(|set| !same_name(&set.name, LIBRARY_SET))
            .flat_map(|set| set.properties.iter())
            .find(|p| same_name(&p.key, PART_NUMBER_KEY))
            .and_then(|p| match &p.value {
                PropertyValue::Text(text) => Some(text.trim().to_owned()),
                PropertyValue::Integer(n) => Some(n.to_string()),
                _ => None,
            })
            .filter(|text| !text.is_empty());
        if let Some(number) = number {
            numbers.push((id, number));
        }
    }
    numbers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_take_the_prefix_digits_and_suffix() {
        let numbering = PartNumbering {
            prefix: "ACME-".to_owned(),
            suffix: "-A".to_owned(),
            digits: 4,
            next: 1,
        };
        assert_eq!(numbering.format(12), "ACME-0012-A");
        assert_eq!(numbering.format(123_456), "ACME-123456-A");
    }

    #[test]
    fn a_reservation_skips_used_numbers_and_moves_on() {
        let mut numbering = PartNumbering {
            prefix: "P".to_owned(),
            digits: 2,
            ..PartNumbering::default()
        };
        let used: BTreeSet<String> = ["p02", " P03 "].iter().map(|n| number_key(n)).collect();
        assert_eq!(numbering.reserve(2, &used).unwrap(), ["P01", "P04"]);
        assert_eq!(numbering.next, 5);
        // Again: never a number given before.
        assert_eq!(numbering.reserve(1, &BTreeSet::new()).unwrap(), ["P05"]);
        assert_eq!(numbering.next, 6);
        assert!(numbering.reserve(0, &BTreeSet::new()).unwrap().is_empty());
        assert_eq!(numbering.next, 6);
    }

    #[test]
    fn rules_are_read_strictly() {
        let read =
            PartNumbering::from_json(&json!({"prefix": "X-", "digits": 3, "next": 7})).unwrap();
        assert_eq!(read.format(read.next), "X-007");
        assert_eq!(PartNumbering::from_json(&read.to_json()).unwrap(), read);
        assert!(PartNumbering::from_json(&json!({"digits": 0})).is_err());
        assert!(PartNumbering::from_json(&json!({"digits": 12})).is_err());
        assert!(PartNumbering::from_json(&json!({"prefix": " X"})).is_err());
        assert!(PartNumbering::from_json(&json!({"suffix": "x".repeat(40)})).is_err());
        assert!(PartNumbering::from_json(&json!({"next": 0})).is_err());
        assert!(PartNumbering::from_json(&json!(3)).is_err());
    }

    #[test]
    fn a_design_stores_its_own_numbers_only() {
        let design = json!({
            "format": "mitcad",
            "components": [
                {"uid": "C1", "name": "Bracket"},
                {"uid": "C2", "name": "Linked", "link": {"path": "other.mitcad"}}
            ],
            "properties": [
                {"owner": "C1", "sets": [
                    {"name": "Library", "properties": [
                        {"key": "Part number", "type": "text", "value": "VENDOR-1"}]},
                    {"name": "Identity", "properties": [
                        {"key": "Part number", "type": "text", "value": " P-0001 "}]}]},
                {"owner": "C2", "sets": [{"name": "Identity", "properties": [
                    {"key": "Part number", "type": "text", "value": "P-0009"}]}]},
                {"owner": "F3.b0", "sets": [{"name": "Identity", "properties": [
                    {"key": "part number", "type": "integer", "value": 42}]}]},
                {"owner": "F4.b0", "sets": [{"name": "Library", "properties": [
                    {"key": "Part number", "type": "text", "value": "VENDOR-2"}]}]}
            ]
        });
        assert_eq!(
            stored_part_numbers(&design.to_string()),
            [
                ("C1".to_owned(), "P-0001".to_owned()),
                ("F3.b0".to_owned(), "42".to_owned())
            ]
        );
        assert!(stored_part_numbers("not a design").is_empty());
    }
}
