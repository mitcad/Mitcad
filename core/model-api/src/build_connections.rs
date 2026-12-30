// SPDX-License-Identifier: MIT
//! What the BUILD answers say of ways of joining two profiles
//! (mitcad#7472; `reference/build.md`, "Connections"): the connection at a
//! junction, what the picker compares, and a connection's preview, made on
//! a copy of the design so that it shows what the command makes.

use serde_json::{Value, json};

use mitcad_model::ids::ComponentUid;
use mitcad_model::internal::build::PartInfo;
use mitcad_model::kernel::Kernel;
use mitcad_model::notice::to_json;
use mitcad_model::{Document, ModelError};
use mitcad_model_build::prelude::*;
use mitcad_model_build::{
    BuildItem, BuildMeta, BuildRole, ConnectionMeta, Junction, MetaValue, Placed, hole_place,
    part_holes,
};

/// A connection tried on a copy of the design: the copy and what the
/// command answers there. None where the kernel makes no copies.
pub(crate) type Trial<K> = Option<Result<(Document<K>, Placed), ModelError>>;

/// Runs a command that connects profiles on a copy of the design.
pub(crate) fn trial<K: Kernel>(
    doc: &Document<K>,
    run: impl FnOnce(&mut Document<K>) -> Result<Placed, ModelError>,
) -> Trial<K> {
    let mut copy = doc.fork()?;
    Some(run(&mut copy).map(|placed| (copy, placed)))
}

/// The leading parts of the connections a command made: a placing's, or a
/// connecting's own.
fn leads(placed: &Placed) -> Vec<ComponentUid> {
    if !placed.connections.is_empty() {
        placed.connections.clone()
    } else if placed.place == "junction" {
        if placed.members.is_empty() {
            placed.component.into_iter().collect()
        } else {
            placed.members.clone()
        }
    } else {
        Vec::new()
    }
}

/// The leading parts with the screws and nuts they brought.
fn parts_of<K: Kernel>(doc: &Document<K>, leads: &[ComponentUid]) -> Vec<ComponentUid> {
    let mut out = Vec::new();
    for lead in leads {
        out.push(*lead);
        let adds = doc
            .assembly()
            .component(*lead)
            .and_then(|c| c.build.as_ref())
            .map(|r| r.adds.clone())
            .unwrap_or_default();
        out.extend(adds.iter().filter_map(|a| match a {
            BuildItem::Component(c) => Some(*c),
            BuildItem::Feature(_) => None,
        }));
    }
    out
}

/// The holes that parts brought into the profiles: each where it starts,
/// the way it goes and its sizes, in the design's coordinates.
fn holes_json<K: Kernel>(doc: &Document<K>, leads: &[ComponentUid]) -> Vec<Value> {
    let mut features = Vec::new();
    for lead in leads {
        if let Some(record) = doc
            .assembly()
            .component(*lead)
            .and_then(|c| c.build.as_ref())
        {
            features.extend(record.adds.iter().filter_map(|a| match a {
                BuildItem::Feature(f) => Some(*f),
                BuildItem::Component(_) => None,
            }));
        }
    }
    let mut out = Vec::new();
    for info in doc.build_parts_info() {
        if info.meta.role != BuildRole::Profile {
            continue;
        }
        let Some(path) = doc.placed_in_host(info.component) else {
            continue;
        };
        let world = doc.host_placement().after(&doc.path_transform(&path));
        let ends = doc
            .part_bounds(info.component)
            .map_or([0.0; 2], |b| [b.min[2], b.max[2]]);
        for hole in part_holes(doc, &info) {
            if !features.contains(&hole.feature) {
                continue;
            }
            let place = hole_place(&hole, ends);
            out.push(json!({
                "component": info.component,
                "at": world.apply_point(hole.origin),
                "direction": world.apply_vector(hole.direction),
                "diameter": hole.diameter,
                "depth": hole.depth,
                "thread": hole.thread,
                "place": place,
            }));
        }
    }
    out
}

/// A tried connection as `build_preview` answers it.
pub(crate) fn trial_json<K: Kernel>(doc: &Document<K>, placed: &Placed) -> Value {
    let leads = leads(placed);
    let parts: Vec<Value> = parts_of(doc, &leads)
        .into_iter()
        .filter_map(|c| {
            let info = doc.part_info(c)?;
            let world = doc
                .host_placement()
                .after(&doc.path_transform(&doc.placed_in_host(c)?));
            let [origin, x_axis, y_axis, z_axis] = mitcad_model::internal::build::parts(&world);
            Some(json!({
                "name": info.name,
                "frame": {"origin": origin, "x_axis": x_axis, "y_axis": y_axis, "z_axis": z_axis},
            }))
        })
        .collect();
    json!({
        "count": leads.len(),
        "parts": parts,
        "holes": holes_json(doc, &leads),
        "warnings": placed.warnings,
        "notices": to_json(&placed.notices),
        "other_end": placed.other_end,
        "problem": null,
    })
}

/// The bodies of a tried connection's parts where they go.
pub(crate) fn trial_bodies<K: Kernel>(doc: &Document<K>, placed: &Placed) -> Vec<K::Shape> {
    let mut out = Vec::new();
    for c in parts_of(doc, &leads(placed)) {
        let Some(path) = doc.placed_in_host(c) else {
            continue;
        };
        let world = doc.host_placement().after(&doc.path_transform(&path));
        out.extend(
            doc.component_bodies(c)
                .into_iter()
                .filter_map(|b| doc.body_shape(b))
                .filter_map(|s| doc.kernel().transform_shape(s, &world, None).ok()),
        );
    }
    out
}

/// What the picker compares of one side of a junction: the library
/// component of the profile, its core bores' diameters.
pub(crate) fn side_json(meta: &BuildMeta, component: Option<&str>) -> Value {
    let bores: Vec<Value> = meta
        .frames
        .iter()
        .filter(|f| f.kind == "bore")
        .map(|f| json!(f.diameter.as_ref().and_then(MetaValue::millimetres)))
        .collect();
    json!({"part": component, "bores": bores})
}

/// [`side_json`] of a placed part.
pub(crate) fn placed_side_json(info: &PartInfo) -> Value {
    side_json(
        &info.meta,
        info.source.as_ref().map(|s| s.library.component.as_str()),
    )
}

/// What connects the profiles at a junction: the library's connection, or
/// the connector's component (`connector`); null without one.
pub(crate) fn connection_json<K: Kernel>(doc: &Document<K>, junction: &Junction) -> Value {
    let lead = |c: &ComponentUid| doc.part_info(*c).map(|i| (*c, i));
    let Some((_, info)) = junction
        .connectors
        .iter()
        .filter_map(lead)
        .find(|(_, i)| i.record.role == BuildRole::Connector)
    else {
        return Value::Null;
    };
    let mut value = match &info.record.connection {
        Some(record) => {
            let meta = ConnectionMeta::read(&record.definition).unwrap_or_default();
            json!({
                "library": record.library, "url": record.url, "rev": record.rev,
                "id": record.id, "name": meta.name, "mounted": record.mounted,
                "mountable": meta.mountable, "connector": false,
            })
        }
        None => match &info.source {
            Some(s) => json!({
                "library": s.library.library, "url": s.library.url, "rev": s.library.rev,
                "id": s.library.component, "name": s.label(), "mounted": false,
                "mountable": false, "connector": true,
            }),
            None => return Value::Null,
        },
    };
    value["flip"] = json!(info.record.connector_flip);
    value["components"] = json!(junction.connectors);
    value
}

/// Junctions with the same text here are joined alike
/// (`build_connect`'s `junctions`): their kind, the two systems, and
/// whether a's end is on b's side or its end.
pub(crate) fn alike(junction: &Junction) -> String {
    let system = |i: usize| {
        junction.systems[i]
            .as_ref()
            .map(|s| s.label())
            .unwrap_or_default()
    };
    format!(
        "{}|{}|{}|{}",
        junction.kind,
        system(0),
        system(1),
        if junction.b.at.starts_with("end_") {
            "end"
        } else {
            "side"
        }
    )
}
