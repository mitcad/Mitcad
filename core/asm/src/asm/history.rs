// SPDX-License-Identifier: MIT
//! The ASM history stream of `.smbh` blobs. After the live entities come
//! `Begin-of-ASM-History-Data` (`history_stream`), one `delta_state` record
//! per operation and `End-of-ASM-History-Section`, then copies of entities
//! as they were before the operations. Each delta state lists bulletins
//! that pair an entity with its copy. Rolling the states back gives the
//! bodies as they were before the newest operations.
//!
//! Layouts *(verified on the corpus, meanings partly assumed)*:
//! - `history_stream`: integers (current state number twice, 0, a count),
//!   then pointers into the delta states: -1, the current state, the oldest
//!   state, -1. These pointers number the delta states from 0 in file
//!   order.
//! - `delta_state`: state number, 1, 0, then pointers to the newer and the
//!   older state and to itself, -1, 0, a boolean, then bulletin boards:
//!   `1 <state> 2` followed by bulletins `1 <before> <after>` and a 0, the
//!   list of boards ending with a 0, then one more integer.
//! - Bulletin pointers use the numbering of the entities, in which the
//!   history section takes no numbers (see [`AsmFile::record_of`]).

use crate::ids::View;

use super::file::AsmFile;
use super::geom::{Cursor, GeomError, Result};
use super::token::Token;

/// The changes of one operation.
#[derive(Clone, Debug, PartialEq)]
pub struct DeltaState {
    /// State number; later states have larger numbers.
    pub id: i64,
    /// (before, after) as record indices: `(None, Some(e))` for an entity
    /// the operation created, `(Some(c), None)` for one it deleted (the
    /// copy `c` stands for the entity), `(Some(c), Some(e))` for a change
    /// (`c` holds the data of `e` before the operation).
    pub bulletins: Vec<(Option<usize>, Option<usize>)>,
}

impl DeltaState {
    /// Numbers of created, changed and deleted entities.
    pub fn counts(&self) -> (usize, usize, usize) {
        let mut n = (0, 0, 0);
        for b in &self.bulletins {
            match b {
                (None, Some(_)) => n.0 += 1,
                (Some(_), Some(_)) => n.1 += 1,
                (Some(_), None) => n.2 += 1,
                (None, None) => {}
            }
        }
        n
    }
}

/// The history of an `.smbh` blob.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    /// From the current state back to the oldest.
    pub states: Vec<DeltaState>,
}

fn err<T>(msg: impl Into<String>) -> Result<T> {
    Err(GeomError(msg.into()))
}

/// Pointers of a record's fields, in order.
fn pointers(file: &AsmFile, record: usize) -> Vec<i64> {
    file.fields(record)
        .iter()
        .filter_map(|t| match t {
            Token::Ptr(p) => Some(*p),
            _ => None,
        })
        .collect()
}

fn parse_state(file: &AsmFile, record: usize) -> Result<(DeltaState, i64, i64)> {
    let r = &file.records[record];
    let mut c = Cursor::new(&file.tokens, r.fields.start);
    let id = c.int()?;
    c.int()?;
    c.int()?;
    let _newer = c.ptr()?;
    let older = c.ptr()?;
    let this = c.ptr()?;
    c.ptr()?;
    c.ptr()?;
    c.boolean()?;
    let entity = |p: i64| -> Result<Option<usize>> {
        if p < 0 {
            return Ok(None);
        }
        file.record_of(p)
            .map(Some)
            .ok_or_else(|| GeomError(format!("bulletin pointer {p} outside the file")))
    };
    let mut bulletins = Vec::new();
    while c.int()? != 0 {
        c.ptr()?; // the board's state
        c.int()?;
        while c.int()? != 0 {
            let before = entity(c.ptr()?)?;
            let after = entity(c.ptr()?)?;
            bulletins.push((before, after));
        }
    }
    if c.pos > r.fields.end {
        return err(format!("delta_state {record} is shorter than expected"));
    }
    Ok((DeltaState { id, bulletins }, older, this))
}

impl History {
    /// The history of the file; `None` when it has none.
    pub fn parse(file: &AsmFile) -> Result<Option<History>> {
        let Some(section) = file.history_section.clone() else {
            return Ok(None);
        };
        if section.is_empty()
            || file.records[section.start].type_name != "Begin-of-ASM-History-Data"
        {
            return err("history section without its header");
        }
        let first_state = section.start + 1;
        let mut parsed = Vec::new();
        for (i, record) in (first_state..section.end).enumerate() {
            if file.records[record].type_name != "delta_state" {
                return err(format!(
                    "record {record} in the history section is not a delta_state"
                ));
            }
            let (state, older, this) = parse_state(file, record)?;
            if this != i as i64 {
                return err(format!("delta_state {record} calls itself {this}"));
            }
            parsed.push((state, older));
        }
        let current = match pointers(file, section.start).get(1) {
            Some(&p) if p >= 0 && (p as usize) < parsed.len() => p as usize,
            _ => return err("history_stream without a current state"),
        };
        let mut states = Vec::new();
        let mut at = Some(current);
        while let Some(i) = at {
            if states.len() > parsed.len() {
                return err("delta states form a cycle");
            }
            let (state, older) = &parsed[i];
            states.push(state.clone());
            at = usize::try_from(*older).ok().filter(|&j| j < parsed.len());
        }
        Ok(Some(History { states }))
    }

    /// Entity -> record holding its data after rolling back the newest
    /// `steps` states (`None`: the entity did not exist yet). Entities not
    /// in the map are unchanged.
    pub fn view(&self, steps: usize) -> View {
        let mut view = View::default();
        for state in self.states.iter().take(steps) {
            // A deleted entity (no `after`) needs nothing: its copy stands
            // for it.
            for &(before, after) in &state.bulletins {
                if let Some(entity) = after {
                    view.insert(entity, before);
                }
            }
        }
        view
    }
}
