// SPDX-License-Identifier: MIT
//! Explode (mitcad#4742, mitcad#4747): the objects selected taken apart,
//! polylines and block references alike. A polyline becomes its segments
//! as lines and arcs (their widths are lost), each keeping its properties;
//! a block reference becomes its block's entities where it places them,
//! every copy of an array reference, keeping their look, with its
//! attributes' values as texts ([`Drafting::explode`]); a region becomes
//! its loops' lines, arcs, circles, elliptical arcs and splines
//! (mitcad#5218). The parts take the object's place in the draw order.
//! Other objects selected are left as they are.

use super::super::select::selected;
use super::super::{Ask, Command, Context, Request, Step, Value};
use super::{add_above, entity, kind_of, path_of, replace_with};
use crate::entity::{Common, EntityKind};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

/// The command `explode`.
#[derive(Default)]
pub struct ExplodeCommand;

/// A new run of Explode.
pub fn make_explode() -> Box<dyn Command> {
    Box::new(ExplodeCommand)
}

impl Command for ExplodeCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Selection, "Objects to explode")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let handles = selected(value, cx.drafting, cx.space, |_| None)?;
        let mut exploded = 0;
        for h in handles {
            let e = entity(cx, h)?;
            match &e.kind {
                EntityKind::Polyline(p) if p.vertices.len() >= 2 => {
                    let parts = path_of(p).curves().iter().map(kind_of).collect();
                    put_parts(cx, h, e.common.clone(), parts)?;
                }
                EntityKind::Insert(_) => {
                    cx.drafting.explode(cx.space, &[h])?;
                }
                // A region's loops as their lines, arcs, circles,
                // elliptical arcs and splines (mitcad#5218).
                EntityKind::Region(r) if !r.loops.is_empty() => {
                    let parts = r.curves().iter().map(kind_of).collect();
                    put_parts(cx, h, e.common.clone(), parts)?;
                }
                _ => continue,
            }
            exploded += 1;
        }
        if exploded == 0 {
            return Err("Explode takes polylines, block references and regions.".to_string());
        }
        Ok(Step::Done)
    }
}

/// Puts the parts in an object's place: each directly above the one
/// before, the object erased.
fn put_parts(
    cx: &mut Context<'_>,
    handle: Handle,
    common: Common,
    parts: Vec<EntityKind>,
) -> Result<(), String> {
    let mut anchor = handle;
    for kind in parts {
        anchor = add_above(cx, common.clone(), kind, anchor)?;
    }
    replace_with(cx, handle, Vec::new())
}
