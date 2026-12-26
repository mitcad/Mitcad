// SPDX-License-Identifier: MIT
//! The numbers of a design file that another version of the design
//! replaces: its user parameters' (mitcad#6878), and its features',
//! occurrences' and components' (mitcad#6880).
//!
//! A design that links a file follows these by their numbers, so a number
//! the file has had is never another one's. A document keeps to that
//! through undo (`document/parameter_numbers.rs`), but an older version,
//! restored or opened from the history and saved over the design, knows
//! nothing of the versions after it. So whoever replaces a design file
//! reads the numbers it has had ([`numbers_had`]) and lets the new
//! content's next ones take numbers after them: a save does it in the state
//! it writes (`Document::save_file` and the saves built on it), a restore
//! in the version's text ([`with_next_numbers`]), of which nothing else
//! changes.

use serde::Deserialize;
use serde::de::IgnoredAny;

use super::FORMAT;
use super::conversation::{members, string_end};
use crate::ids::{
    ComponentUid, FeatureUid, LARGEST_U32_ID, LARGEST_U64_ID, OccurrenceUid, leaves_reserve,
};

/// The fields of a design file with the numbers its next occurrence,
/// component, feature and parameter take, in the order a save writes them;
/// with each the fields that a save writes right before it, the nearest
/// first, the last of them always there.
const FIELDS: [(&str, &[&str]); 4] = [
    (
        "next_occurrence",
        &["occurrences", "components", "root_component", "parameters"],
    ),
    (
        "next_component",
        &[
            "next_occurrence",
            "occurrences",
            "components",
            "root_component",
            "parameters",
        ],
    ),
    ("next_feature", &["edge_places", "found_edges", "features"]),
    (
        "next_parameter",
        &["next_feature", "edge_places", "found_edges", "features"],
    ),
];

/// The numbers after the last ones of each kind; 0 for a kind that nothing
/// is known of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NextNumbers {
    pub parameters: u32,
    pub features: u64,
    pub occurrences: u32,
    pub components: u32,
}

impl NextNumbers {
    /// The further one of each kind's.
    pub fn or_later(self, other: Self) -> Self {
        Self {
            parameters: self.parameters.max(other.parameters),
            features: self.features.max(other.features),
            occurrences: self.occurrences.max(other.occurrences),
            components: self.components.max(other.components),
        }
    }

    /// Whether opening a file with them takes them all.
    fn readable(self) -> bool {
        leaves_reserve(self.parameters)
            && leaves_reserve(self.features.saturating_sub(1))
            && leaves_reserve(self.occurrences.saturating_sub(1))
            && leaves_reserve(self.components.saturating_sub(1))
    }

    /// As [`FIELDS`] has them.
    fn in_order(self) -> [u64; 4] {
        [
            self.occurrences.into(),
            self.components.into(),
            self.features,
            self.parameters.into(),
        ]
    }
}

/// The part of a design file that numbers its parameters, features,
/// occurrences and components; the rest is passed over unread.
#[derive(Deserialize)]
struct Head {
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    parameters: Vec<Parameter>,
    #[serde(default)]
    next_parameter: Option<u32>,
    #[serde(default)]
    features: Vec<Feature>,
    #[serde(default)]
    next_feature: Option<u64>,
    #[serde(default)]
    occurrences: Vec<Occurrence>,
    #[serde(default)]
    next_occurrence: Option<u32>,
    #[serde(default)]
    components: Vec<Component>,
    #[serde(default)]
    next_component: Option<u32>,
}

#[derive(Deserialize)]
struct Parameter {
    #[serde(default)]
    id: Option<u32>,
    #[serde(default)]
    owner: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct Feature {
    /// None in a version 1 file, whose features are numbered in order.
    #[serde(default)]
    uid: Option<FeatureUid>,
}

#[derive(Deserialize)]
struct Occurrence {
    uid: OccurrenceUid,
}

#[derive(Deserialize)]
struct Component {
    uid: ComponentUid,
}

struct Numbers {
    /// The numbers after the last ones the file has or, as far as it says,
    /// has had; of the parameters, the user parameters' alone.
    had: NextNumbers,
    /// The numbers the next ones take.
    next: NextNumbers,
}

/// The number after the largest one `listed`, or the one `saved` where that
/// is further; None where opening the file refuses one of them for being
/// above `largest`.
fn after(listed: impl Iterator<Item = u64>, saved: Option<u64>, largest: u64) -> Option<u64> {
    let last = listed.max().unwrap_or(0);
    if last > largest {
        return None;
    }
    let next = saved.unwrap_or(0).max(last + 1);
    (next <= largest + 1).then_some(next)
}

/// [`after`] for numbers of 32 bits.
fn after_u32(listed: impl Iterator<Item = u32>, saved: Option<u32>) -> Option<u32> {
    let next = after(
        listed.map(u64::from),
        saved.map(u64::from),
        LARGEST_U32_ID.into(),
    )?;
    u32::try_from(next).ok()
}

/// The numbers of the design file text `text`, counted as opening it does;
/// None for text that is no design file or whose numbers are damaged.
fn numbers(text: &str) -> Option<Numbers> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let head: Head = serde_json::from_str(text).ok()?;
    if head.format.as_deref() != Some(FORMAT) {
        return None;
    }
    let (mut user, mut next) = (0u32, 0u32);
    for parameter in &head.parameters {
        let id = parameter.id.map_or(next, |id| id.max(next));
        if !leaves_reserve(id) {
            return None;
        }
        next = id + 1;
        // A feature's own parameter (`d1`) is known by its number to
        // nothing outside the design.
        if parameter.owner.is_none() {
            user = next;
        }
    }
    let saved = head.next_parameter.unwrap_or(0);
    let had = NextNumbers {
        parameters: user.max(saved),
        features: after(
            (1..)
                .zip(&head.features)
                .map(|(place, feature)| feature.uid.map_or(place, |uid| uid.0)),
            head.next_feature,
            LARGEST_U64_ID,
        )?,
        occurrences: after_u32(
            head.occurrences.iter().map(|o| o.uid.0),
            head.next_occurrence,
        )?,
        components: after_u32(head.components.iter().map(|c| c.uid.0), head.next_component)?,
    };
    let next = NextNumbers {
        parameters: next.max(saved),
        ..had
    };
    had.readable().then_some(Numbers { had, next })
}

/// The numbers after the last ones that the user parameters, features,
/// occurrences and components of the design file text `text` have or have
/// had; all 0 for text that is no design file (no design follows it).
pub fn numbers_had(text: &str) -> NextNumbers {
    numbers(text).map(|numbers| numbers.had).unwrap_or_default()
}

/// The design file text `text` whose next parameter, feature, occurrence
/// and component take no number below `next`, written as a save writes it;
/// None when they take none anyway, and for text that is no design file.
/// Nothing else of the text changes.
pub fn with_next_numbers(text: &str, next: NextNumbers) -> Option<String> {
    let own = numbers(text)?.next;
    if !next.readable() {
        return None;
    }
    let mut out: Option<String> = None;
    for ((field, before), (next, own)) in FIELDS
        .into_iter()
        .zip(next.in_order().into_iter().zip(own.in_order()))
    {
        if next > own {
            let raised = with_number(out.as_deref().unwrap_or(text), field, before, next)?;
            out = Some(raised);
        }
    }
    out
}

/// `text` with the number `next` in its top-level `field`, which goes after
/// the first of the fields `before` that is there when it is new.
fn with_number(text: &str, field: &str, before: &[&str], next: u64) -> Option<String> {
    let members = members(text)?;
    let mut out = text.to_owned();
    if let Some(member) = members.iter().find(|member| member.key == field) {
        out.replace_range(member.value_start..member.end, &next.to_string());
        return Some(out);
    }
    let first = members.first()?;
    let before = before
        .iter()
        .find_map(|key| members.iter().find(|member| member.key == *key))
        .or(members.last())?;
    // Laid out as the file's first field is.
    let gap = &text[text.find('{')? + 1..first.start];
    let colon = &text[string_end(text.as_bytes(), first.start)?..first.value_start];
    out.insert_str(before.end, &format!(",{gap}\"{field}\"{colon}{next}"));
    Some(out)
}

/// Whether two design file texts are the same but for the numbers their
/// next parameter, feature, occurrence and component take: a version, and
/// the same version restored after a later one had more of them.
pub fn same_but_next_numbers(a: &str, b: &str) -> bool {
    a == b || without_next_numbers(a) == without_next_numbers(b)
}

fn without_next_numbers(text: &str) -> String {
    let mut out = text.to_owned();
    for (field, _) in FIELDS {
        // A quick look first: most files have none.
        if out.contains(field)
            && let Some(members) = members(&out)
            && let Some(index) = members.iter().position(|member| member.key == field)
            && index > 0
        {
            // From the end of the field before it: its comma goes too.
            out.replace_range(members[index - 1].end..members[index].end, "");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Width (0), a feature's d1 (1) and Height (2), as a save lays it out.
    const SAVED: &str = r#"{
  "format": "mitcad",
  "version": 2,
  "parameters": [
    { "name": "Width", "expression": "4 mm" },
    { "name": "d1", "expression": "5 mm", "owner": "F1" },
    { "name": "Height", "expression": "6 mm" }
  ],
  "features": [],
  "bodies": []
}
"#;

    /// A sketch (F2), a component (C3) and its occurrence (O4), as a save
    /// lays them out.
    const PLACED: &str = r#"{
  "format": "mitcad",
  "version": 2,
  "parameters": [],
  "components": [
    { "uid": "C3", "name": "Base" }
  ],
  "occurrences": [
    { "uid": "O4", "component": "C3", "number": 1 }
  ],
  "features": [
    { "uid": "F2", "name": "Sketch1", "type": "sketch" }
  ],
  "bodies": []
}
"#;

    fn parameters(next: u32) -> NextNumbers {
        NextNumbers {
            parameters: next,
            ..NextNumbers::default()
        }
    }

    fn with_next_parameter(text: &str, next: u32) -> Option<String> {
        with_next_numbers(text, parameters(next))
    }

    #[test]
    fn the_numbers_a_file_has_had() {
        assert_eq!(numbers_had(SAVED).parameters, 3);
        // A feature's own parameter counts for the next number alone.
        let owned = SAVED.replace(
            r#""6 mm" }"#,
            r#""6 mm" },
    { "name": "d2", "expression": "7 mm", "owner": "F1" }"#,
        );
        assert_eq!(numbers_had(&owned).parameters, 3);
        assert_eq!(with_next_parameter(&owned, 4), None);
        // A number of its own, and the next one saved after a deletion.
        let own = SAVED.replace(r#""name": "Height","#, r#""name": "Height", "id": 7,"#);
        assert_eq!(numbers_had(&own).parameters, 8);
        assert_eq!(
            numbers_had(&with_next_parameter(SAVED, 12).unwrap()).parameters,
            12
        );
        for other in ["", "no design", "{}", "[1]", r#"{"format": "other"}"#] {
            assert_eq!(numbers_had(other), NextNumbers::default(), "{other}");
            assert_eq!(with_next_parameter(other, 5), None, "{other}");
        }
        // A number too large to be read back is not taken over.
        let large = with_next_parameter(SAVED, 12)
            .unwrap()
            .replace("12", &u32::MAX.to_string());
        assert_eq!(numbers_had(&large).parameters, 0);
        assert_eq!(with_next_parameter(SAVED, u32::MAX), None);
    }

    #[test]
    fn only_the_next_number_is_written() {
        assert_eq!(with_next_parameter(SAVED, 3), None);
        let kept = with_next_parameter(SAVED, 4).unwrap();
        assert_eq!(
            kept,
            SAVED.replace(
                "  \"features\": [],\n",
                "  \"features\": [],\n  \"next_parameter\": 4,\n"
            )
        );
        // Its own number is raised in place, never lowered.
        assert_eq!(with_next_parameter(&kept, 4), None);
        assert_eq!(
            with_next_parameter(&kept, 9).unwrap(),
            kept.replace("\"next_parameter\": 4", "\"next_parameter\": 9")
        );
        // After the fields a save writes before it, in the file's layout.
        assert_eq!(
            with_next_parameter(
                "\u{feff}{\"format\":\"mitcad\",\"features\":[],\"next_feature\":5,\"views\":[]}",
                2
            )
            .unwrap(),
            "\u{feff}{\"format\":\"mitcad\",\"features\":[],\"next_feature\":5,\
             \"next_parameter\":2,\"views\":[]}"
        );
    }

    #[test]
    fn a_version_is_the_same_design_with_another_next_number() {
        let kept = with_next_parameter(SAVED, 4).unwrap();
        assert!(same_but_next_numbers(SAVED, &kept));
        assert!(same_but_next_numbers(
            &kept,
            &with_next_parameter(SAVED, 9).unwrap()
        ));
        assert!(!same_but_next_numbers(
            &kept,
            &SAVED.replace("4 mm", "5 mm")
        ));
    }

    #[test]
    fn features_occurrences_and_components_have_numbers_too() {
        let placed = NextNumbers {
            parameters: 0,
            features: 3,
            occurrences: 5,
            components: 4,
        };
        assert_eq!(numbers_had(PLACED), placed);
        assert_eq!(with_next_numbers(PLACED, placed), None);
        // Each on its own, where a save writes it.
        let later = NextNumbers {
            parameters: 6,
            features: 7,
            occurrences: 8,
            components: 9,
        };
        let kept = with_next_numbers(PLACED, later).unwrap();
        assert_eq!(
            kept,
            PLACED
                .replace(
                    "  \"features\": [",
                    "  \"next_occurrence\": 8,\n  \"next_component\": 9,\n  \"features\": [",
                )
                .replace(
                    "  \"bodies\": []",
                    "  \"next_feature\": 7,\n  \"next_parameter\": 6,\n  \"bodies\": []",
                )
        );
        assert_eq!(numbers_had(&kept), later);
        assert!(same_but_next_numbers(PLACED, &kept));
        let one = NextNumbers {
            components: 9,
            ..placed
        };
        assert_eq!(
            with_next_numbers(PLACED, one).unwrap(),
            PLACED.replace(
                "  \"features\": [",
                "  \"next_component\": 9,\n  \"features\": ["
            )
        );
        // Raised in place, never lowered.
        assert_eq!(with_next_numbers(&kept, placed), None);
        assert_eq!(
            with_next_numbers(
                &kept,
                NextNumbers {
                    features: 12,
                    ..one
                }
            )
            .unwrap(),
            kept.replace("\"next_feature\": 7", "\"next_feature\": 12")
        );
        // None at all in a design with nothing in it.
        let empty = numbers_had(SAVED);
        assert_eq!(
            (empty.features, empty.occurrences, empty.components),
            (1, 1, 1)
        );
        // A version 1 file's features are numbered in order.
        let first = r#"{"format": "mitcad", "version": 1, "parameters": [],
            "features": [{"type": "sketch"}, {"type": "sketch"}]}"#;
        assert_eq!(numbers_had(first).features, 3);
        // Damaged numbers, which opening refuses, are not taken over.
        for (from, to) in [
            ("\"F2\"", "\"F18446744073709551614\"".to_owned()),
            ("\"O4\"", format!("\"O{}\"", LARGEST_U32_ID + 1)),
            ("\"C3\"", "\"3\"".to_owned()),
        ] {
            assert_eq!(
                numbers_had(&PLACED.replace(from, &to)),
                NextNumbers::default(),
                "{to}"
            );
        }
        let out_of_reach = NextNumbers {
            occurrences: u32::MAX,
            ..placed
        };
        assert_eq!(with_next_numbers(PLACED, out_of_reach), None);
    }
}
