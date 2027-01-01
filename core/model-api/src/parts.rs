// SPDX-License-Identifier: MIT
//! The api's commands and queries in parts that compile apart (W-156).
//!
//! The api is generic over the kernel, and all of it for the application's
//! kernel is more than one compile can hold. Here it is cut by subject:
//! what answers a subject's queries ([`Answers`]) and runs its commands
//! ([`Families`]), which share most of their code. Each part is a function
//! that a crate of `core/ffi-parts` compiles on its own. They meet in two
//! tables ([`mitcad_model::instances`]): [`QueryTable`] and
//! [`CommandTable`], apart so that a crate that asks queries only does not
//! compile the commands.
//!
//! What runs a command or asks a query inside another (a script's checks, a
//! box made of a sheet's features) goes through the tables too, by the
//! methods of [`crate::DocumentApi`]: so no part compiles another.
//!
//! - A new query: an arm in `Document::query_here` (`lib.rs`), or in its
//!   subject's file here with its name in that file's list of patterns.
//! - A new family of commands: a row in its subject's `families`.
//! - Of two subjects the one whose code it calls: what a part calls of
//!   another's subject is compiled in both.

use serde_json::Value;

use mitcad_model::Document;
use mitcad_model::instances::{Instances, Table};
use mitcad_model::kernel::Kernel;

use crate::dispatch::CommandFamily;
use crate::{ApiError, EntriesHere, Query};

mod assembly;
mod cam;
mod drawing;
mod model;
mod simulation;

pub(crate) use assembly::assembly_queries;
pub(crate) use cam::cam_queries;
pub(crate) use drawing::drawing_queries;
pub(crate) use simulation::simulation_queries;

type Answer<K> = fn(&Document<K>, Query) -> Result<Value, ApiError>;
type Run<K> = fn(&mut Document<K>, Value) -> Result<Value, ApiError>;
type RunText<K> = fn(&mut Document<K>, &str) -> Result<String, ApiError>;

/// What answers the queries of a subject.
pub struct Answers<K: Kernel>(Answer<K>);

/// The families of commands of a subject.
pub struct Families<K: Kernel>(fn() -> Vec<CommandFamily<K>>);

/// What reads and answers a query: the document's own queries itself, a
/// subject's by its [`Answers`].
pub struct QueryEntry<K: Kernel>(fn(&Document<K>, &str) -> Result<String, ApiError>);

/// What reads and runs a command, the document's own ones and previews; a
/// family's by its [`Families`].
pub struct CommandEntry<K: Kernel> {
    command: RunText<K>,
    preview: RunText<K>,
    run: Run<K>,
}

/// The queries for one kernel.
pub struct QueryTable<K: Kernel> {
    entry: QueryEntry<K>,
    assembly: Answers<K>,
    cam: Answers<K>,
    drawing: Answers<K>,
    simulation: Answers<K>,
}

/// The commands for one kernel.
pub struct CommandTable<K: Kernel> {
    entry: CommandEntry<K>,
    families: [Families<K>; 5],
}

/// Copies of function pointers, whatever the kernel (a derive would ask it
/// to be `Copy` too).
macro_rules! copied {
    ($($name:ident),*) => {$(
        impl<K: Kernel> Clone for $name<K> {
            fn clone(&self) -> Self {
                *self
            }
        }

        impl<K: Kernel> Copy for $name<K> {}
    )*};
}
copied!(
    Answers,
    Families,
    QueryEntry,
    CommandEntry,
    QueryTable,
    CommandTable
);

impl<K: Kernel> Answers<K> {
    pub fn assembly() -> Self {
        Self(assembly::answer)
    }

    pub fn cam() -> Self {
        Self(cam::answer)
    }

    pub fn drawing() -> Self {
        Self(drawing::answer)
    }

    pub fn simulation() -> Self {
        Self(simulation::answer)
    }

    pub(crate) fn answer(self, doc: &Document<K>, query: Query) -> Result<Value, ApiError> {
        (self.0)(doc, query)
    }
}

impl<K: Kernel> Families<K> {
    pub fn model() -> Self {
        Self(model::families)
    }

    pub fn assembly() -> Self {
        Self(assembly::families)
    }

    pub fn cam() -> Self {
        Self(cam::families)
    }

    pub fn drawing() -> Self {
        Self(drawing::families)
    }

    pub fn simulation() -> Self {
        Self(simulation::families)
    }
}

impl<K: Kernel> QueryEntry<K> {
    pub fn here() -> Self {
        Self(Document::query_here)
    }
}

impl<K: Kernel> CommandEntry<K> {
    pub fn here() -> Self {
        Self {
            command: Document::command_here,
            preview: Document::preview_here,
            run: Document::run_command_here,
        }
    }
}

impl<K: Kernel> QueryTable<K> {
    pub fn new(
        entry: QueryEntry<K>,
        assembly: Answers<K>,
        cam: Answers<K>,
        drawing: Answers<K>,
        simulation: Answers<K>,
    ) -> Self {
        Self {
            entry,
            assembly,
            cam,
            drawing,
            simulation,
        }
    }

    /// The table with its functions compiled in the calling crate.
    pub(crate) fn here() -> Self {
        Self::new(
            QueryEntry::here(),
            Answers::assembly(),
            Answers::cam(),
            Answers::drawing(),
            Answers::simulation(),
        )
    }

    /// The table that queries for this kernel go through.
    pub(crate) fn of() -> Self {
        K::Instances::table(Self::here)
    }

    pub(crate) fn query(self, doc: &Document<K>, json: &str) -> Result<String, ApiError> {
        (self.entry.0)(doc, json)
    }

    pub(crate) fn assembly(self) -> Answers<K> {
        self.assembly
    }

    pub(crate) fn cam(self) -> Answers<K> {
        self.cam
    }

    pub(crate) fn drawing(self) -> Answers<K> {
        self.drawing
    }

    pub(crate) fn simulation(self) -> Answers<K> {
        self.simulation
    }
}

impl<K: Kernel> CommandTable<K> {
    /// `families` in the order in which they are asked for a command.
    pub fn new(entry: CommandEntry<K>, families: [Families<K>; 5]) -> Self {
        Self { entry, families }
    }

    /// The table with its functions compiled in the calling crate.
    pub(crate) fn here() -> Self {
        Self::new(
            CommandEntry::here(),
            [
                Families::model(),
                Families::assembly(),
                Families::cam(),
                Families::drawing(),
                Families::simulation(),
            ],
        )
    }

    /// The table that commands for this kernel go through.
    pub(crate) fn of() -> Self {
        K::Instances::table(Self::here)
    }

    pub(crate) fn command(self, doc: &mut Document<K>, json: &str) -> Result<String, ApiError> {
        (self.entry.command)(doc, json)
    }

    pub(crate) fn preview(self, doc: &mut Document<K>, json: &str) -> Result<String, ApiError> {
        (self.entry.preview)(doc, json)
    }

    pub(crate) fn run(self, doc: &mut Document<K>, value: Value) -> Result<Value, ApiError> {
        (self.entry.run)(doc, value)
    }

    pub(crate) fn families(self) -> Vec<CommandFamily<K>> {
        self.families.iter().flat_map(|part| (part.0)()).collect()
    }
}

impl<K: Kernel> Table for QueryTable<K> {
    fn keep_all() {
        K::keep_instances();
    }
}

impl<K: Kernel> Table for CommandTable<K> {
    fn keep_all() {
        K::keep_instances();
    }
}

/// A query in a subject's list of patterns without an arm in its `answer`
/// (`every_listed_query_has_an_arm` refuses one).
fn no_arm(subject: &str) -> ApiError {
    ApiError(format!("the {subject} queries have no answer to this one"))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    /// The names in `Query::<name>` of a text.
    fn queries(text: &str) -> impl Iterator<Item = &str> {
        text.split("Query::").skip(1).map(|rest| {
            rest.split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
                .unwrap_or_default()
        })
    }

    /// The queries in a subject's list of patterns, and those with an arm in
    /// its `answer`: read by the indentation that rustfmt gives the arms. An
    /// arm with a guard does not answer every such query, so it is none.
    fn listed_and_answered(text: &str) -> (BTreeSet<&str>, BTreeSet<&str>) {
        let (_, list) = text.split_once("macro_rules! ").expect("a list");
        let (list, rest) = list.split_once("\n}\n").expect("the list's end");
        let (_, answer) = rest.split_once("fn answer<").expect("an answer");
        let (answer, _) = answer.split_once("\n}\n").expect("the answer's end");
        let arms = answer
            .lines()
            .filter_map(|line| line.strip_prefix("        "))
            .filter(|line| line.starts_with("Query::") || line.starts_with("| Query::"))
            .map(|line| line.split("=>").next().unwrap_or_default())
            .filter(|pattern| !pattern.contains(" if "));
        (queries(list).collect(), arms.flat_map(queries).collect())
    }

    /// Behind a list of patterns the compiler does not see a missing arm:
    /// the query would give the error of `no_arm`.
    #[test]
    fn every_listed_query_has_an_arm() {
        let subjects = [
            ("assembly", include_str!("parts/assembly.rs")),
            ("cam", include_str!("parts/cam.rs")),
            ("drawing", include_str!("parts/drawing.rs")),
            ("simulation", include_str!("parts/simulation.rs")),
        ];
        for (subject, text) in subjects {
            let (listed, answered) = listed_and_answered(text);
            assert!(!listed.is_empty(), "{subject}");
            assert_eq!(listed, answered, "{subject}: its list, its arms");
        }
        // A new subject's list belongs above too.
        let lists = include_str!("parts.rs")
            .lines()
            .filter(|line| line.starts_with("pub(crate) use ") && line.ends_with("_queries;"));
        assert_eq!(lists.count(), subjects.len());
    }
}
