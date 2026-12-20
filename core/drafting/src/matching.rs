// SPDX-License-Identifier: MIT
//! Match Properties between entities (mitcad#5228): the general
//! properties ([`crate::layers::match_properties`]) and the special ones
//! of the established command's settings, each copied only between
//! entities of the kinds that have it:
//!
//! - **Text**: a text's or multiline text's style and height, and a
//!   text's width factor and oblique angle (from a text).
//! - **Dimension**: a dimension's style and its overrides; the dimension
//!   is laid out again.
//! - **Hatch**: a hatch's pattern, its angle, scale and spacing, or its
//!   solid or gradient fill (its boundary stays).
//! - **Polyline**: a polyline's width.
//! - **Viewport**: a viewport's scale (its center and size stay) and the
//!   layers it freezes.
//! - **Table**: a table's style.
//! - **Multileader**: a multileader's style, its leader type, its arrow
//!   and arrow size, its landing, dogleg and landing gap.
//!
//! Nothing walks a space: the caller gives the entities.

use crate::dimension::style::{dimension_of, dimension_of_mut, overrides, set_override};
use crate::entity::{Entity, EntityKind};
use crate::layers::{MatchProperty, match_properties};
use crate::tables::Tables;

/// Copies the properties `which` of `source` onto `target`, the special
/// ones where both kinds have them; a text's box is measured again in
/// its style (`tables`).
pub fn match_entity(
    source: &Entity,
    target: &mut Entity,
    which: &[MatchProperty],
    tables: &Tables,
) {
    match_properties(&source.common, &mut target.common, which);
    for property in which {
        match property {
            MatchProperty::Text => match_text(&source.kind, &mut target.kind),
            MatchProperty::Dimension => {
                if let (Some(from), Some(to)) = (
                    dimension_of(&source.kind),
                    dimension_of_mut(&mut target.kind),
                ) {
                    to.style = from.style;
                    let old: Vec<u16> = overrides(&target.common.attached)
                        .into_iter()
                        .map(|(code, _)| code)
                        .collect();
                    for code in old {
                        set_override(&mut target.common.attached, code, None);
                    }
                    for (code, value) in overrides(&source.common.attached) {
                        set_override(&mut target.common.attached, code, Some(&value));
                    }
                    crate::dimension::refresh(&mut target.kind);
                }
            }
            MatchProperty::Hatch => {
                if let (EntityKind::Hatch(from), EntityKind::Hatch(to)) =
                    (&source.kind, &mut target.kind)
                {
                    to.pattern = from.pattern.clone();
                    to.solid = from.solid;
                    to.style = from.style;
                    to.pattern_type = from.pattern_type;
                    to.angle = from.angle;
                    to.scale = from.scale;
                    to.double = from.double;
                    to.pattern_lines = from.pattern_lines.clone();
                    to.gradient = from.gradient.clone();
                }
            }
            MatchProperty::Polyline => {
                if let (EntityKind::Polyline(from), EntityKind::Polyline(to)) =
                    (&source.kind, &mut target.kind)
                {
                    to.width = from.width;
                }
            }
            MatchProperty::Viewport => {
                if let (EntityKind::Viewport(from), EntityKind::Viewport(to)) =
                    (&source.kind, &mut target.kind)
                {
                    if let Some(scale) = from.scale()
                        && to.height > 0.0
                    {
                        to.view_height = to.height * scale;
                    }
                    to.frozen_layers = from.frozen_layers.clone();
                }
            }
            MatchProperty::Table => {
                if let (EntityKind::Table(from), EntityKind::Table(to)) =
                    (&source.kind, &mut target.kind)
                {
                    to.style = from.style;
                }
            }
            MatchProperty::Multileader => {
                if let (EntityKind::MLeader(from), EntityKind::MLeader(to)) =
                    (&source.kind, &mut target.kind)
                {
                    to.style = from.style;
                    to.leader_type = from.leader_type;
                    to.arrow = from.arrow;
                    to.arrow_size = from.arrow_size;
                    to.landing = from.landing;
                    to.dogleg = from.dogleg;
                    to.landing_gap = from.landing_gap;
                }
            }
            MatchProperty::Layer
            | MatchProperty::Color
            | MatchProperty::Linetype
            | MatchProperty::Lineweight
            | MatchProperty::LinetypeScale
            | MatchProperty::Transparency
            | MatchProperty::PlotStyle => {}
        }
    }
    target.text_face = tables.text_face(&target.kind);
}

/// Whether [`match_entity`] copies `property` from an entity of kind
/// `source` onto one of kind `target` (mitcad#5324): a general property
/// always, a special one only when both kinds have it.
pub fn copies(property: MatchProperty, source: &EntityKind, target: &EntityKind) -> bool {
    let text = |k: &EntityKind| matches!(k, EntityKind::Text(_) | EntityKind::MText(_));
    match property {
        MatchProperty::Text => text(source) && text(target),
        MatchProperty::Dimension => {
            dimension_of(source).is_some() && dimension_of(target).is_some()
        }
        MatchProperty::Hatch => {
            matches!(source, EntityKind::Hatch(_)) && matches!(target, EntityKind::Hatch(_))
        }
        MatchProperty::Polyline => {
            matches!(source, EntityKind::Polyline(_)) && matches!(target, EntityKind::Polyline(_))
        }
        MatchProperty::Viewport => {
            matches!(source, EntityKind::Viewport(_)) && matches!(target, EntityKind::Viewport(_))
        }
        MatchProperty::Table => {
            matches!(source, EntityKind::Table(_)) && matches!(target, EntityKind::Table(_))
        }
        MatchProperty::Multileader => {
            matches!(source, EntityKind::MLeader(_)) && matches!(target, EntityKind::MLeader(_))
        }
        MatchProperty::Layer
        | MatchProperty::Color
        | MatchProperty::Linetype
        | MatchProperty::Lineweight
        | MatchProperty::LinetypeScale
        | MatchProperty::Transparency
        | MatchProperty::PlotStyle => true,
    }
}

/// A text's style and height, a text's width factor and oblique angle
/// from a text.
fn match_text(source: &EntityKind, target: &mut EntityKind) {
    let (style, height) = match source {
        EntityKind::Text(t) => (t.style, t.height),
        EntityKind::MText(t) => (t.style, t.height),
        _ => return,
    };
    match (source, target) {
        (EntityKind::Text(from), EntityKind::Text(to)) => {
            to.style = from.style;
            to.height = from.height;
            to.width_factor = from.width_factor;
            to.oblique = from.oblique;
        }
        (_, EntityKind::Text(to)) => {
            to.style = style;
            to.height = height;
        }
        (_, EntityKind::MText(to)) => {
            to.style = style;
            to.height = height;
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "matching_tests.rs"]
mod tests;
