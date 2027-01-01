// SPDX-License-Identifier: MIT
//! Post Process of some of a setup's operations (mitcad#2806, GitHub
//! mitcad/Mitcad#875): `cam_post` with `operations`.
//!
//! The operations are written in the setup's order, each computed as in
//! the whole setup, after the setup's earlier operations (a finish after
//! its roughing, a rest machining after what it follows), so each has the
//! moves it has in the whole program: the program runs only after the
//! operations it leaves out have cut, and its name says so. The posts
//! frame it as any program (start, tool changes, spindle starts, end);
//! a lathe finish whose roughing cycle is not in the program is written as
//! moves (`mitcad_cam::turning::post`).

use serde_json::{Value, json};

use super::super::{ModelError, invalid};
use crate::cam::CamSetup;

/// Some of a setup's operations to post.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PostSelection {
    /// The operations' ids, in the setup's order.
    pub ids: Vec<u32>,
    /// Their names, in the setup's order.
    pub names: Vec<String>,
    /// The setup's operations that run before the last of them and are
    /// left out (not suppressed): what they cut, the selection's moves
    /// take as cut.
    pub earlier: usize,
    /// Those operations' ids, in the setup's order; with `after` given, its
    /// operations in their place (Split output by tool, mitcad#8006).
    pub cut_first: Vec<u32>,
    /// The program's name: the setup's, the operations' and the earlier
    /// ones left out.
    pub name: String,
}

impl PostSelection {
    /// The selection `operations` asks of `setup`: none for the whole
    /// setup (no list, or every operation of the setup named). Refused in
    /// words for an empty list, an operation that is not the setup's and
    /// a selection whose operations are all suppressed. `after`: the
    /// operations that run before the program, when they are not the
    /// setup's earlier ones; none of the program's own.
    pub fn of(
        setup: &CamSetup,
        operations: Option<&[u32]>,
        after: Option<&[u32]>,
    ) -> Result<Option<Self>, ModelError> {
        let Some(asked) = operations else {
            if after.is_some() {
                return Err(invalid(
                    "Choose the operations to post after the ones that run before them.",
                ));
            }
            return Ok(None);
        };
        if asked.is_empty() {
            return Err(invalid("Choose the operations to post: none were chosen."));
        }
        if asked
            .iter()
            .any(|id| !setup.operations.iter().any(|o| o.id == *id))
        {
            return Err(invalid(
                "An operation to post is not one of the setup's: post the operations of each \
                 setup from that setup.",
            ));
        }
        if after.is_some_and(|ids| {
            ids.iter()
                .any(|id| asked.contains(id) || !setup.operations.iter().any(|o| o.id == *id))
        }) {
            return Err(invalid(
                "The operations that run before a program are others of its setup than its own.",
            ));
        }
        let chosen: Vec<_> = setup
            .operations
            .iter()
            .filter(|o| asked.contains(&o.id))
            .collect();
        if chosen.len() == setup.operations.len() {
            return Ok(None);
        }
        if chosen.iter().all(|o| o.suppressed) {
            return Err(invalid(
                "The chosen operations are suppressed: unsuppress one to post it, or post the \
                 setup.",
            ));
        }
        let last = setup
            .operations
            .iter()
            .rposition(|o| asked.contains(&o.id))
            .unwrap_or(0);
        let runs_before = |at: usize, id: u32| match after {
            Some(after) => after.contains(&id),
            None => at < last && !asked.contains(&id),
        };
        let cut_first: Vec<u32> = setup
            .operations
            .iter()
            .enumerate()
            .filter(|(at, o)| !o.suppressed && runs_before(*at, o.id))
            .map(|(_, o)| o.id)
            .collect();
        let earlier = cut_first.len();
        let names: Vec<String> = chosen.iter().map(|o| o.name.clone()).collect();
        let mut name = format!("{}: {} only", setup.name, names.join(", "));
        match earlier {
            0 => {}
            1 => name.push_str(" (after 1 earlier operation)"),
            n => name.push_str(&format!(" (after {n} earlier operations)")),
        }
        Ok(Some(PostSelection {
            ids: chosen.iter().map(|o| o.id).collect(),
            names,
            earlier,
            cut_first,
            name,
        }))
    }

    /// `cam_post`'s result for the selection: `selection` added, and no
    /// `compare` or `record`, which are of the setup's whole program
    /// (mitcad#2838): a selection is neither compared with it nor recorded
    /// in its place.
    pub fn mark(&self, value: &mut Value) {
        if let Value::Object(map) = value {
            map.remove("compare");
            map.remove("record");
            map.insert(
                "selection".to_owned(),
                json!({
                    "operations": self.ids,
                    "names": self.names,
                    "earlier": self.earlier,
                    "name": self.name,
                }),
            );
        }
    }
}
