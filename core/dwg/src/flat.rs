// SPDX-License-Identifier: MIT
//! The 2D content of a drawing's model space as a [`mitcad_dxf::Drawing`]:
//! its layers (with their line weights and line types, mitcad#5403) and
//! its lines, arcs, circles, points, ellipses and texts
//! (what [`crate::write`] writes, mitcad#728), for the tests that read a
//! written drawing back. Other entities are left out.

use std::collections::BTreeMap;

use mitcad_dxf::{Drawing, Geometry, Layer, Linetype, Point2, Text, Units};

use crate::DwgFile;
use crate::objects::{Color, EntityData, Kind};

/// The model space's 2D entities in handle order, with their layers.
pub fn drawing(file: &DwgFile) -> Drawing {
    space(file, 2, None)
}

/// The 2D entities of the drawing's sheet (mitcad#3855, a drawing template
/// read into a sheet template): the paper space's when it has any of the
/// entities above, else the model space's; the entities of that space left
/// out (block references, polylines, hatches and the rest) counted in the
/// drawing's `warnings` as `skipped <count> <type> entities`, as the DXF
/// reader words them.
pub fn sheet_drawing(file: &DwgFile) -> Drawing {
    let paper = space(file, 1, None);
    let entmode = if paper.entities.is_empty() { 2 } else { 1 };
    let mut skipped = BTreeMap::new();
    let mut out = space(file, entmode, Some(&mut skipped));
    for (kind, count) in skipped {
        out.warnings
            .push(format!("skipped {count} {kind} entities"));
    }
    out
}

/// The 2D entities of one space (`entmode` 1: paper, 2: model), and the
/// types of the others there counted in `skipped` (the paper space's
/// viewports not, which every sheet has).
fn space(
    file: &DwgFile,
    entmode: u8,
    mut skipped: Option<&mut BTreeMap<String, usize>>,
) -> Drawing {
    let units = file
        .header
        .as_ref()
        .and_then(|h| h.insunits)
        .and_then(|code| Units::from_code(i32::from(code)))
        .unwrap_or_default();
    let mut out = Drawing::new(units);
    out.version = Some(file.version.id().to_owned());
    // The line types by handle; the drawing's own ones (not ByBlock,
    // ByLayer or Continuous) with their dashes, as the DXF reader keeps
    // them (mitcad#5403).
    let mut linetypes = BTreeMap::new();
    for o in file.objects.values() {
        if let Kind::LineType(t) = &o.kind {
            linetypes.insert(o.handle, t.name.clone());
            let standard = ["BYBLOCK", "BYLAYER", "CONTINUOUS"]
                .iter()
                .any(|n| n.eq_ignore_ascii_case(&t.name));
            if !standard {
                out.linetypes.push(Linetype {
                    name: t.name.clone(),
                    description: t.description.clone(),
                    elements: t.elements.clone(),
                });
            }
        }
    }
    let mut names = BTreeMap::new();
    for o in file.objects.values() {
        if let Kind::Layer(l) = &o.kind {
            let mut layer = Layer::new(l.name.clone());
            if let Color::Index(i) = l.color {
                layer.color = i16::from(i);
            }
            layer.visible = !l.off;
            layer.frozen = l.frozen;
            layer.lineweight = l.lineweight;
            if let Some(name) = l.linetype.and_then(|h| linetypes.get(&h)) {
                layer.linetype = name.clone();
            }
            names.insert(o.handle, l.name.clone());
            out.layers.push(layer);
        }
    }
    let p = |q: [f64; 3]| Point2::new(q[0], q[1]);
    for o in file.objects.values() {
        let Kind::Entity(common, data) = &o.kind else {
            continue;
        };
        if common.entmode != entmode {
            continue;
        }
        let geometry = match data {
            EntityData::Line { start, end } => Geometry::Line {
                start: p(*start),
                end: p(*end),
            },
            EntityData::Circle {
                center,
                radius,
                angles: None,
            } => Geometry::Circle {
                center: p(*center),
                radius: *radius,
            },
            EntityData::Circle {
                center,
                radius,
                angles: Some((start, end)),
            } => Geometry::arc(p(*center), *radius, *start, *end),
            EntityData::Point(q) => Geometry::Point(p(*q)),
            EntityData::Ellipse {
                center,
                major,
                ratio,
                start,
                end,
            } => Geometry::Ellipse {
                center: p(*center),
                major_axis: p(*major),
                ratio: *ratio,
                start_param: *start,
                end_param: *end,
            },
            EntityData::Text {
                position,
                height,
                rotation,
                value,
                ..
            } => Geometry::Text(Text {
                position: p(*position),
                height: *height,
                rotation: *rotation,
                content: if file.version < crate::Version::R2007 {
                    crate::write::decode(value)
                } else {
                    value.clone()
                },
                ..Default::default()
            }),
            _ => {
                if let Some(skipped) = skipped.as_deref_mut()
                    && o.type_name != "VIEWPORT"
                {
                    *skipped.entry(o.type_name.clone()).or_default() += 1;
                }
                continue;
            }
        };
        let layer = common
            .layer
            .and_then(|h| names.get(&h).cloned())
            .unwrap_or_else(|| "0".to_owned());
        out.push(layer, geometry);
    }
    out
}
