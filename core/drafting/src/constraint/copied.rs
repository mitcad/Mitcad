// SPDX-License-Identifier: MIT
//! The dimensional constraints of a drawing copied with its component
//! (mitcad#6726): which of the design's parameters and tables their
//! expressions read ([`Reads`]), so that those come along, and the
//! expressions with the names these have in the copy ([`renamed`]).
//!
//! A name is the drawing's own constraint first, as in
//! [`super::expression`]: such a name is no parameter of the design, and a
//! parameter's new name that a constraint of the drawing has already would
//! be read as that constraint. The constraint then takes the next free name
//! of its kind, so every expression goes on meaning what it meant.

use std::collections::{BTreeSet, HashMap, HashSet};

use mitcad_expr::Expr;

use crate::handle::Handle;
use crate::space::Drafting;

/// What dimensional constraints' expressions read of the design.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    /// The parameters' names (also of ones the design does not have).
    pub parameters: BTreeSet<String>,
    /// The names of the tables values are looked up in.
    pub tables: BTreeSet<String>,
}

impl Reads {
    /// Adds what the constraints of `drafting` read.
    pub fn add(&mut self, drafting: &Drafting) {
        let own = own_names(drafting);
        for c in drafting.constraints.iter() {
            let Some(expr) = c
                .dimensional
                .as_ref()
                .and_then(|d| Expr::parse(&d.expression).ok())
            else {
                continue;
            };
            self.parameters.extend(
                expr.references()
                    .into_iter()
                    .filter(|name| !own.contains(name))
                    .map(str::to_owned),
            );
            self.tables.extend(
                expr.table_references()
                    .into_iter()
                    .map(|(table, _)| table.to_owned()),
            );
        }
    }
}

/// The names of the drawing's dimensional constraints.
fn own_names(drafting: &Drafting) -> HashSet<&str> {
    drafting
        .constraints
        .iter()
        .filter_map(|c| c.name())
        .collect()
}

/// The drawing with its dimensional constraints' expressions reading the
/// design's parameters and tables by their names in the copy (`parameters`
/// and `tables`: each name with its new one, all at once); None when
/// nothing changes. The values stay as they are.
pub fn renamed(
    drafting: &Drafting,
    parameters: &HashMap<String, String>,
    tables: &HashMap<String, String>,
) -> Option<Drafting> {
    if drafting.constraints.is_empty() {
        return None;
    }
    let mut reads = Reads::default();
    reads.add(drafting);
    // The parameters' new names, and below those of the drawing's own
    // constraints that give way: no name is both.
    let mut names: HashMap<&str, String> = HashMap::new();
    // The names the expressions read the design's parameters by in the copy.
    let mut taken: HashSet<String> = HashSet::new();
    for name in &reads.parameters {
        let new = parameters.get(name).unwrap_or(name);
        taken.insert(new.clone());
        if new != name {
            names.insert(name.as_str(), new.clone());
        }
    }
    let own = own_names(drafting);
    for c in drafting.constraints.iter() {
        let Some(name) = c.name().filter(|name| taken.contains(*name)) else {
            continue;
        };
        let prefix = c.kind.name_prefix();
        let free = (1..)
            .map(|n| format!("{prefix}{n}"))
            .find(|n| !own.contains(n.as_str()) && !taken.contains(n));
        if let Some(free) = free {
            taken.insert(free.clone());
            names.insert(name, free);
        }
    }

    let mut edits: HashMap<Handle, (String, String)> = HashMap::new();
    let mut handles: Vec<Handle> = Vec::new();
    for c in drafting.constraints.iter() {
        let Some(d) = &c.dimensional else {
            continue;
        };
        let name = names.get(d.name.as_str()).unwrap_or(&d.name);
        let expression = rewritten(&d.expression, &names, tables);
        if *name != d.name || expression != d.expression {
            handles.push(c.handle);
            edits.insert(c.handle, (name.clone(), expression));
        }
    }
    if handles.is_empty() {
        return None;
    }
    let mut copy = drafting.clone();
    copy.constraints.modify_many(&handles, |c| {
        if let (Some(d), Some((name, expression))) =
            (c.dimensional.as_mut(), edits.remove(&c.handle))
        {
            d.name = name;
            d.expression = expression;
        }
    });
    Some(copy)
}

/// An expression with its names and its tables renamed, the rest of its
/// text kept; one that does not parse is left as it is.
fn rewritten(
    text: &str,
    names: &HashMap<&str, String>,
    tables: &HashMap<String, String>,
) -> String {
    let Ok(expr) = Expr::parse(text) else {
        return text.to_owned();
    };
    let mut edits: Vec<(usize, usize, &str)> = Vec::new();
    for (name, span) in expr.reference_spans() {
        if let Some(new) = names.get(name) {
            edits.push((span.start, span.end, new.as_str()));
        }
    }
    for (table, _, span) in expr.column_reference_spans() {
        if let Some(new) = tables.get(table) {
            edits.push((span.start, span.start + table.len(), new.as_str()));
        }
    }
    edits.sort_unstable();
    let mut out = String::with_capacity(text.len());
    let mut kept = 0;
    for (start, end, new) in edits {
        out.push_str(&text[kept..start]);
        out.push_str(new);
        kept = end;
    }
    out.push_str(&text[kept..]);
    out
}

#[cfg(test)]
mod tests;
