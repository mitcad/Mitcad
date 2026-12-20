// SPDX-License-Identifier: MIT
//! A dynamic block reference's visibility state set (mitcad#4755).
//!
//! A reference shows a dynamic block through an anonymous block (`*U…`,
//! tagged `AcDbBlockRepBTag` with the dynamic block's handle) that holds
//! what its state shows. Setting a state makes a new such block of the
//! dynamic block's entities: those the visibility parameter does not
//! govern and those the state shows, copied as the block defines them,
//! with the reference's other dynamic values (a stretched length, a flip)
//! built again ([`super::values`], mitcad#5191). The reference then shows
//! it. A value MitCad does not build (one the block's constraints drive,
//! one of actions it does not decode) gives way to the block's own:
//! [`StateSet::reset`] says when that happened.
//!
//! The state's name is written where the drawing keeps it: the
//! reference's `ACAD_ENHANCEDBLOCKDATA` record that named the former
//! state (the layout the samples show, [`super`]). A reference without
//! such a record gets MitCad's own extended data ([`STATE_APP`], a 1000
//! group with the name); no record of the file's layout is made up.
//! [`super::reference`] reads either.
//!
//! The former anonymous block stays (another reference may show it);
//! nothing walks the drawing's entities.

use std::collections::HashSet;

use serde::Serialize;

use super::values::{prepared, rebuild};
use super::{APP_DATA_CACHE, ENHANCED_BLOCK_DATA, REPRESENTATION, dictionary_entry};
use crate::dxf::constraints::entries;
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

/// MitCad's extended data on a reference with the visibility state it
/// shows, when its drawing keeps no record of it.
pub const STATE_APP: &str = "MITCAD_VISIBILITY_STATE";

/// What setting a reference's visibility state did.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StateSet {
    /// The reference.
    pub reference: Handle,
    /// The state, as the block names it.
    pub state: String,
    /// The anonymous block the reference now shows.
    pub representation: Handle,
    /// Whether the drawing's own record of the state was written (false:
    /// MitCad's extended data).
    pub record: bool,
    /// Whether another dynamic value of the reference gave way to the
    /// block's own (one MitCad does not build).
    pub reset: bool,
}

/// The visibility states of a reference's dynamic block, in its order;
/// None when the entity is no dynamic block's reference or its block has
/// no visibility parameter MitCad reads.
pub fn visibility_states(d: &Drafting, e: &Entity) -> Option<Vec<String>> {
    let r = super::reference(d, e)?;
    let def = super::dynamic_block(d, r.block)?;
    let v = def.visibility?;
    Some(v.states.into_iter().map(|s| s.name).collect())
}

/// MitCad's own record of a reference's state, when it is one of these.
pub(super) fn own_state(e: &Entity, states: &[String]) -> Option<String> {
    let x = e.common.attached.xdata_of(STATE_APP)?;
    let name = x.groups.iter().find(|g| g.0 == 1000)?.1.trim();
    states.iter().find(|s| s.as_str() == name).cloned()
}

/// A copy of a block's entity with handles of its own.
pub(super) fn renew(e: &mut Entity, d: &mut Drafting) {
    e.handle = d.next_handle();
    if let EntityKind::Insert(i) = &mut e.kind {
        for a in &mut i.attributes {
            a.handle = d.next_handle();
        }
    }
    e.common.attached.xdictionary = Handle::NONE;
    e.common.attached.reactors.clear();
    d.copy_context_data(e);
}

/// An anonymous block name (`*U<n>`) no block has.
pub(super) fn free_name(d: &Drafting) -> String {
    let names: HashSet<String> = d
        .tables
        .blocks
        .iter()
        .map(|b| b.name.to_lowercase())
        .collect();
    let mut n = d.tables.blocks.len();
    loop {
        let name = format!("*U{n}");
        if !names.contains(&name.to_lowercase()) {
            return name;
        }
        n += 1;
    }
}

/// Writes the state into the reference's record that names one of the
/// states; false when it has none.
pub(super) fn write_record(d: &mut Drafting, e: &Entity, states: &[String], state: &str) -> bool {
    let Some(data) = dictionary_entry(d, e.common.attached.xdictionary, REPRESENTATION)
        .and_then(|r| dictionary_entry(d, r, APP_DATA_CACHE))
        .and_then(|c| dictionary_entry(d, c, ENHANCED_BLOCK_DATA))
    else {
        return false;
    };
    let Some(records) = d.objects.get(data) else {
        return false;
    };
    let record = entries(&records.groups).into_iter().find_map(|(_, h)| {
        let o = d.objects.get(h)?;
        let names_state = o.kind.trim().eq_ignore_ascii_case("XRECORD")
            && o.groups
                .iter()
                .any(|g| g.0 == 1 && states.iter().any(|s| s.as_str() == g.1.trim()));
        names_state.then_some(h)
    });
    let Some(record) = record else {
        return false;
    };
    d.objects.modify(record, |o| {
        if let Some(g) = o
            .groups
            .iter_mut()
            .find(|g| g.0 == 1 && states.iter().any(|s| s.as_str() == g.1.trim()))
        {
            g.1 = state.to_string();
        }
    })
}

/// Sets the visibility state a dynamic block's reference in a space shows,
/// by the state's name (any case), keeping its other dynamic values.
/// Refused in words, with nothing changed, for another entity, a block
/// without visibility states MitCad reads and a name the block has no
/// state of.
pub fn set_visibility_state(
    d: &mut Drafting,
    space: &SpaceId,
    reference: Handle,
    state: &str,
) -> Result<StateSet, String> {
    let (e, def, old) = prepared(d, space, reference)?;
    let Some(v) = &def.visibility else {
        return Err("The block has no visibility states MitCad can read.".to_string());
    };
    let wanted = state.trim();
    let Some(chosen) = v
        .states
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(wanted))
    else {
        return Err(format!("The block has no visibility state “{wanted}”."));
    };
    let name = chosen.name.clone();
    let mut new = old.clone();
    new.state = Some(name.clone());
    let done = rebuild(d, space, &e, &def, &old, &new)?;
    Ok(StateSet {
        reference,
        state: name,
        representation: done.representation,
        record: done.record,
        reset: done.reset,
    })
}
