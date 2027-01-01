// SPDX-License-Identifier: MIT
//! Which method runs a JSON command (mitcad#585). The enums of commands
//! and queries are declared with the name of each variant
//! (`named_enum!`), and the families of commands are one table of those
//! names and the method that runs them, a subject's in its file under
//! `parts/` (`Document::command_families` is all of them): a new family is
//! one row there, and a command its enum does not list cannot be sent
//! elsewhere.

use serde_json::Value;

use super::ApiError;
use super::parts::CommandTable;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

/// Declares an internally tagged enum of commands or queries with the
/// name of each variant on the wire written before it:
///
/// ```text
/// named_enum! {
///     #[derive(Debug, Deserialize)]
///     #[serde(tag = "cmd", deny_unknown_fields)]
///     pub(crate) enum ExampleCommand {
///         "do_this" => DoThis { value: f64 },
///         "do_that" => DoThat(Box<That>),
///         "stop" => Stop,
///     }
/// }
/// ```
///
/// Each variant gets `#[serde(rename = "<name>")]`, and the enum's `NAMES`
/// lists the names in the variants' order (the order serde's error for an
/// unknown name lists them in). The enum's other attributes and the
/// variants' own (documentation, the fields and their attributes) are kept
/// as they are; a variant must not have a `rename` of its own.
macro_rules! named_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $(
                $(#[$variant_meta:meta])*
                $wire:literal => $variant:ident
                $({ $($fields:tt)* })?
                $(( $($tuple:tt)* ))?
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        $vis enum $name {
            $(
                $(#[$variant_meta])*
                #[serde(rename = $wire)]
                $variant $({ $($fields)* })? $(( $($tuple)* ))?,
            )*
        }

        impl $name {
            /// The variants' names on the wire (the `cmd` or `query` of the
            /// JSON), in the variants' order.
            // The document's own commands and the queries are listed only
            // by the tests.
            #[allow(dead_code)]
            pub(crate) const NAMES: &'static [&'static str] = &[$($wire),*];
        }
    };
}
pub(crate) use named_enum;

/// A family of commands and the method that runs them.
pub(super) struct CommandFamily<K: Kernel> {
    /// Its commands' names (its enum's `NAMES`).
    pub(super) names: &'static [&'static str],
    /// Also every other name with this prefix, so that the family's own
    /// error lists its commands for an unknown one.
    pub(super) prefix: Option<&'static str>,
    /// Reads the command and runs it.
    pub(super) run: fn(&mut Document<K>, Value) -> Result<Value, ApiError>,
}

impl<K: Kernel> CommandFamily<K> {
    /// Whether the family runs the command of this name.
    pub(super) fn runs(&self, cmd: &str) -> bool {
        self.names.contains(&cmd) || self.prefix.is_some_and(|prefix| cmd.starts_with(prefix))
    }
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait DispatchOps<K: Kernel> {
    /// The families of commands besides the document's own (`Command`,
    /// which takes every other name, so that its error lists its commands
    /// for an unknown one). A new family is one row in its subject's file
    /// under `parts/`.
    fn command_families() -> Vec<CommandFamily<K>>;
}

impl<K: Kernel> DispatchOps<K> for Document<K> {
    fn command_families() -> Vec<CommandFamily<K>> {
        CommandTable::of().families()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde::Deserialize;
    use serde_json::{Value, json};

    use super::DispatchOps;
    use crate::{Command, DocumentApi};
    use mitcad_model::Document;
    use mitcad_model::testing::MockKernel;

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Inner {
        name: String,
    }

    named_enum! {
        /// Every kind of variant the macro takes.
        #[derive(Debug, Deserialize)]
        #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
        enum Example {
            /// A unit variant, with a name its own would not give.
            "first.one" => First,
            // A struct variant whose fields have attributes of their own.
            "second" => Second {
                value: f64,
                #[serde(default)]
                flag: bool,
            },
            "third_one" => Third(Inner),
        }
    }

    fn example(value: Value) -> Result<Example, String> {
        serde_json::from_value(value).map_err(|e| e.to_string())
    }

    #[test]
    fn named_enum_variants_take_their_names() {
        assert!(matches!(
            example(json!({"cmd": "first.one"})),
            Ok(Example::First)
        ));
        match example(json!({"cmd": "second", "value": 2.5})) {
            Ok(Example::Second { value, flag }) => assert_eq!((value, flag), (2.5, false)),
            other => panic!("{other:?}"),
        }
        match example(json!({"cmd": "third_one", "name": "x"})) {
            Ok(Example::Third(inner)) => assert_eq!(inner.name, "x"),
            other => panic!("{other:?}"),
        }
        // The fields' attributes are kept.
        let error = example(json!({"cmd": "second", "value": 1, "other": 0})).unwrap_err();
        assert!(error.contains("unknown field `other`"), "{error}");
        // The variants' own names (and `rename_all`'s) are not names on the
        // wire, and an unknown name's error lists the names in order.
        for name in ["First", "first", "third"] {
            let error = example(json!({"cmd": name})).unwrap_err();
            assert!(
                error.contains(&format!(
                    "unknown variant `{name}`, expected one of `first.one`, `second`, `third_one`"
                )),
                "{error}"
            );
        }
    }

    /// Every command of every family's enum reaches the family's method,
    /// each of the document's own (`Command`) reaches
    /// `run_document_command`, and no name is in two lists.
    #[test]
    fn every_command_reaches_its_family() {
        let families = Document::<MockKernel>::command_families();
        let family_of = |cmd: &str| families.iter().position(|family| family.runs(cmd));
        let mut all: Vec<&str> = Command::NAMES.to_vec();
        for (index, family) in families.iter().enumerate() {
            assert!(!family.names.is_empty(), "family {index} has no commands");
            for &name in family.names {
                assert_eq!(family_of(name), Some(index), "{name}");
                if let Some(prefix) = family.prefix {
                    assert!(name.starts_with(prefix), "{name} is not {prefix}…");
                }
            }
            all.extend(family.names);
        }
        for &name in Command::NAMES {
            assert_eq!(family_of(name), None, "{name} is taken by a family");
        }
        let unique: BTreeSet<&str> = all.iter().copied().collect();
        assert_eq!(unique.len(), all.len(), "a command name in two lists");
        // Unknown names: the sketch's own error, else the document's.
        let sketch = family_of("sketch.create");
        assert!(sketch.is_some());
        assert_eq!(family_of("sketch.no_such_command"), sketch);
        assert_eq!(family_of("no_such_command"), None);
        // 3D sketches' own (mitcad#1522): not the planar sketch's.
        let sketch3d = family_of("sketch3d.create");
        assert!(sketch3d.is_some() && sketch3d != sketch);
        assert_eq!(family_of("sketch3d.no_such_command"), sketch3d);
        assert_eq!(family_of("sketch3d.add_line"), sketch3d);
        assert_eq!(family_of("sketch.add_line"), sketch);
    }

    /// Every family's command, sent through `Document::command`, is read by
    /// its own enum: with a field no command has, each is refused for that
    /// field (or, `link_gears`, for its missing gear), never as an unknown
    /// command, and nothing runs.
    #[test]
    fn every_family_command_is_read_by_its_own_enum() {
        let mut doc = Document::new(MockKernel::default());
        for family in Document::<MockKernel>::command_families() {
            for &name in family.names {
                let command = json!({"cmd": name, "no_such_field": 0});
                let error = doc
                    .command(&command.to_string())
                    .expect_err(name)
                    .to_string();
                assert!(!error.contains("unknown variant"), "{name}: {error}");
                assert!(
                    error.contains("no_such_field") || error == "link_gears needs a gear",
                    "{name}: {error}"
                );
            }
        }
        // An unknown command is refused with all of the document's commands,
        // in their order (the enum's own list, so that a new command needs
        // no change here); an unknown sketch command with the sketch's.
        let error = doc.command(r#"{"cmd": "fly"}"#).unwrap_err().to_string();
        assert_eq!(Command::NAMES.first(), Some(&"begin_command"));
        assert_eq!(
            error,
            format!(
                "invalid command: unknown variant `fly`, expected one of `{}`",
                Command::NAMES.join("`, `")
            )
        );
        assert_eq!(Command::NAMES[0], "begin_command");
        let error = doc
            .command(r#"{"cmd": "sketch.fly"}"#)
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with(
                "invalid sketch command: unknown variant `sketch.fly`, expected one of \
                 `sketch.create`, "
            ),
            "{error}"
        );
        let error = doc
            .command(r#"{"cmd": "sketch3d.fly"}"#)
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with(
                "invalid 3D sketch command: unknown variant `sketch3d.fly`, expected one of \
                 `sketch3d.create`, "
            ),
            "{error}"
        );
    }
}
