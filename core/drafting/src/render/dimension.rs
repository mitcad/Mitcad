// SPDX-License-Identifier: MIT
//! The renderer's dimensions without a block (mitcad#4745): what the
//! sheets' dimension drawing lays out ([`crate::dimension::layout`]), its
//! lines, arcs and arrowheads in the dimension's pen, its texts as runs in
//! the sheets' font. Without the layout installed (the crate alone) such
//! a dimension draws nothing.

use std::collections::hash_map::DefaultHasher;
use std::f64::consts::TAU;
use std::hash::Hash;

use mitcad_geom2d::geometry::P2;

use super::{Affine, Pen, PenGroup, Renderer, TileBuilder, flat, segments};
use crate::dimension::layout::{Drawn, TextAnchor, drawn};
use crate::entity::Entity;
use crate::tables::Tables;
use crate::text::fonts::text_width;

/// The dimension styles' part of [`super::style_key`]: every variable a
/// dimension without a block is drawn by.
pub(super) fn style_key(tables: &Tables, h: &mut DefaultHasher) {
    for s in tables.dim_styles.iter() {
        (
            s.handle,
            s.decimals,
            s.angle_decimals,
            s.zeros,
            s.decimal_separator,
            s.text_inside_horizontal,
            s.text_outside_horizontal,
            &s.text_format,
        )
            .hash(h);
        for v in [
            s.scale,
            s.text_height,
            s.extension_offset,
            s.length_factor,
            s.arrow_size,
            s.text_gap,
            s.extension_beyond,
        ] {
            v.to_bits().hash(h);
        }
        format!("{:?}", s.extra).hash(h);
    }
}

impl Renderer<'_> {
    /// A dimension laid out by the sheets' dimension drawing.
    pub(super) fn dimension(
        &self,
        entity: &Entity,
        map: &Affine,
        pen: &Pen,
        out: &mut TileBuilder,
    ) {
        let Some(laid) = drawn(
            self.drafting,
            &self.space,
            entity,
            Some(self.view_annotation),
        ) else {
            return;
        };
        let tolerance = 0.5 * self.pixel / map.stretch().max(1e-12);
        let group = self.group_of(pen, out);
        self.drawn_into(&laid, map, tolerance, group);
    }

    /// What a layout drew, mapped, into a pen's group.
    fn drawn_into(&self, laid: &Drawn, map: &Affine, tolerance: f64, group: &mut PenGroup) {
        for [a, b] in &laid.lines {
            group.lines.push(flat(&[map.apply(*a), map.apply(*b)]));
        }
        for arc in &laid.arcs {
            let sweep = (arc.end - arc.start).rem_euclid(TAU);
            let sweep = if sweep == 0.0 && arc.end != arc.start {
                TAU
            } else {
                sweep
            };
            let n = segments(arc.radius, sweep, tolerance);
            let points: Vec<P2> = (0..=n)
                .map(|i| {
                    let t = arc.start + sweep * i as f64 / n as f64;
                    map.apply([
                        arc.center[0] + arc.radius * t.cos(),
                        arc.center[1] + arc.radius * t.sin(),
                    ])
                })
                .collect();
            group.lines.push(flat(&points));
        }
        for fill in laid.fills.iter().filter(|f| f.len() >= 3) {
            let ring: Vec<P2> = fill.iter().map(|p| map.apply(*p)).collect();
            group.fills.push(vec![flat(&ring)]);
        }
        for t in &laid.texts {
            let along = [t.angle.cos(), t.angle.sin()];
            let width = text_width(&t.text, t.height);
            let back = match t.anchor {
                TextAnchor::Start => 0.0,
                TextAnchor::Middle => width / 2.0,
                TextAnchor::End => width,
            };
            let start = [t.at[0] - along[0] * back, t.at[1] - along[1] * back];
            if let Some(run) = self.run(map, start, along, t.height, width, &t.text) {
                group.texts.push(run);
            }
        }
    }
}
