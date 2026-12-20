// SPDX-License-Identifier: MIT
//! Annotative objects' context data through the transforms (mitcad#5015):
//! a representation's context data object stays among the raw objects as
//! the file has it, and the map its entity was moved, turned, scaled or
//! mirrored by since it was read is kept beside it (`ScaleRep::moved`,
//! made by `crate::transform::transform_common`, so that Move, Copy,
//! Rotate, Scale, Mirror, Stretch, Align, the arrays, the grips, a block's
//! entities placed out of it and a paste all map it). [`context_object`]
//! gives the object with its points and sizes mapped, as the DXF writer
//! writes it; [`Drafting::copy_context_data`] gives a copy of an entity
//! copies of its objects with new handles.
//!
//! What maps, after the object's scale (DXF 340), by its class: a text's
//! insertion and alignment points (10, 11), rotation (50) and height
//! (140); a multiline text's direction (10), insertion point (11) and
//! sizes (40 to 46); a dimension's text and dimension line points (10,
//! 11); a block reference's insertion point (10), rotation (50) and scale
//! factors (41 to 43); a hatch's pattern lines (53 angle, 43 and 44 base
//! point, 45 and 46 offset, 49 dashes), its points (10, 11) and a scale
//! written alone (10); a leader's vertices (10) and direction (11); a
//! multileader's points (10, 12, 15, 110), directions (11, 13, 111, 112)
//! and sizes (40, 41, 140, 145). A direction of no length (a normal along
//! Z) stays.

use mitcad_geom2d::geometry::{P2, norm};

use super::ScaleRep;
use crate::entity::Entity;
use crate::handle::Handle;
use crate::raw::{RawGroup, RawObject};
use crate::space::Drafting;
use crate::store::Store;
use crate::transform::Similarity;

/// How a context data class's groups map.
struct Rules {
    /// Points: their x and y codes.
    points: &'static [(i32, i32)],
    /// Directions, of unit length.
    directions: &'static [(i32, i32)],
    /// Displacements.
    vectors: &'static [(i32, i32)],
    /// Angles, radians.
    angles: &'static [i32],
    /// Lengths and scale factors.
    lengths: &'static [i32],
}

const NONE: Rules = Rules {
    points: &[],
    directions: &[],
    vectors: &[],
    angles: &[],
    lengths: &[],
};

/// The rules of a context data class (the object's DXF type).
fn rules(kind: &str) -> Rules {
    let kind = kind.to_ascii_uppercase();
    if kind.contains("MTEXTOBJECTCONTEXTDATA") {
        Rules {
            // Its place, written twice (mitcad#5033).
            points: &[(11, 21), (12, 22)],
            directions: &[(10, 20)],
            lengths: &[40, 41, 42, 43, 44, 45, 46],
            ..NONE
        }
    } else if kind.contains("TEXTOBJECTCONTEXTDATA") {
        Rules {
            points: &[(10, 20), (11, 21)],
            angles: &[50],
            lengths: &[140],
            ..NONE
        }
    } else if kind.contains("DIMOBJECTCONTEXTDATA") {
        Rules {
            points: &[(10, 20), (11, 21)],
            ..NONE
        }
    } else if kind.contains("BLKREFOBJECTCONTEXTDATA") {
        Rules {
            points: &[(10, 20)],
            angles: &[50],
            lengths: &[41, 42, 43],
            ..NONE
        }
    } else if kind.contains("HATCHSCALECONTEXTDATA") {
        Rules {
            points: &[(10, 20), (11, 21), (43, 44)],
            vectors: &[(45, 46)],
            angles: &[53],
            lengths: &[10, 49],
            ..NONE
        }
    } else if kind.contains("MLEADEROBJECTCONTEXTDATA") {
        Rules {
            points: &[(10, 20), (12, 22), (15, 25), (110, 120)],
            directions: &[(11, 21), (13, 23), (111, 121), (112, 122)],
            lengths: &[40, 41, 140, 145],
            ..NONE
        }
    } else if kind.contains("LEADEROBJECTCONTEXTDATA") {
        Rules {
            points: &[(10, 20)],
            directions: &[(11, 21)],
            ..NONE
        }
    } else {
        NONE
    }
}

/// Whether `code` and the code after it (`next`) are a pair of `table`.
fn paired(table: &[(i32, i32)], code: i32, next: Option<i32>) -> bool {
    table.iter().any(|(x, y)| *x == code && next == Some(*y))
}

fn number(g: &RawGroup) -> Option<f64> {
    g.1.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn set(g: &mut RawGroup, value: f64) {
    if number(g) != Some(value) {
        g.1 = format!("{value}");
    }
}

/// Maps a context data object's groups after its scale (DXF 340) by `m`,
/// by the rules of its class (`kind`, see the module); the groups before
/// it and those that do not read as numbers stay.
pub fn map_context(kind: &str, groups: &mut [RawGroup], m: &Similarity) {
    let Some(at) = groups.iter().position(|g| g.0 == 340) else {
        return;
    };
    let rules = rules(kind);
    let mut i = at + 1;
    while i < groups.len() {
        let code = groups[i].0;
        let next = groups.get(i + 1).map(|g| g.0);
        let point = paired(rules.points, code, next);
        let direction = paired(rules.directions, code, next);
        let vector = paired(rules.vectors, code, next);
        if point || direction || vector {
            if let (Some(x), Some(y)) = (number(&groups[i]), number(&groups[i + 1])) {
                let p: P2 = [x, y];
                let q = if point {
                    m.apply(p)
                } else if vector {
                    m.vector(p)
                } else if norm(p) > 0.0 {
                    m.direction(p)
                } else {
                    p
                };
                set(&mut groups[i], q[0]);
                set(&mut groups[i + 1], q[1]);
            }
            i += 2;
            continue;
        }
        if let Some(v) = number(&groups[i]) {
            if rules.angles.contains(&code) {
                set(&mut groups[i], m.angle(v));
            } else if rules.lengths.contains(&code) {
                set(&mut groups[i], m.length(v));
            }
        }
        i += 1;
    }
}

/// A representation's context data object as it now is: the raw object
/// it names, its points and sizes mapped by what its entity was moved by
/// since it was read ([`ScaleRep::moved`]). None when the drawing has no
/// such object (a representation added in MitCad).
pub fn context_object(objects: &Store<RawObject>, rep: &ScaleRep) -> Option<RawObject> {
    if rep.context.is_none() {
        return None;
    }
    let mut out = RawObject::clone(objects.get(rep.context)?);
    if let Some(m) = &rep.moved {
        map_context(&out.kind, &mut out.groups, m);
    }
    Some(out)
}

impl Drafting {
    /// Gives a copy of an annotative entity copies of its
    /// representations' context data objects with new handles
    /// (mitcad#5015), so that the copy and its original each map their
    /// own; a representation whose object the drawing lacks is written
    /// with a new one. Nothing for another entity.
    pub fn copy_context_data(&mut self, e: &mut Entity) {
        let Some(a) = e.common.annotative.as_deref_mut() else {
            return;
        };
        for rep in &mut a.scales {
            if rep.context.is_none() {
                continue;
            }
            let Some(object) = self.objects.get(rep.context) else {
                rep.context = Handle::NONE;
                rep.moved = None;
                continue;
            };
            let mut copy = RawObject::clone(object);
            copy.handle = self.seed.next_handle();
            rep.context = copy.handle;
            self.objects.push(copy);
        }
    }

    /// Gives a pasted entity copies of its representations' context data
    /// objects that came with it (`objects`, a clip's) with new handles;
    /// a representation whose object did not come is written with a new
    /// one.
    pub fn paste_context_data(&mut self, e: &mut Entity, objects: &[RawObject]) {
        let Some(a) = e.common.annotative.as_deref_mut() else {
            return;
        };
        for rep in &mut a.scales {
            if rep.context.is_none() {
                continue;
            }
            match objects.iter().find(|o| o.handle == rep.context) {
                Some(object) => {
                    let mut copy = object.clone();
                    copy.handle = self.seed.next_handle();
                    rep.context = copy.handle;
                    self.objects.push(copy);
                }
                None => {
                    rep.context = Handle::NONE;
                    rep.moved = None;
                }
            }
        }
    }
}

/// The context data objects of entities' representations that a drawing
/// has, for a clip of them.
pub fn context_objects_of<'a>(
    objects: &Store<RawObject>,
    entities: impl IntoIterator<Item = &'a Entity>,
) -> Vec<RawObject> {
    let mut out: Vec<RawObject> = Vec::new();
    for e in entities {
        let Some(a) = e.common.annotative.as_deref() else {
            continue;
        };
        for rep in &a.scales {
            if rep.context.is_none() || out.iter().any(|o| o.handle == rep.context) {
                continue;
            }
            if let Some(o) = objects.get(rep.context) {
                out.push(RawObject::clone(o));
            }
        }
    }
    out
}
