// SPDX-License-Identifier: MIT
//! The `shaft_groove_sizes` query (mitcad#6397): the standards of retaining
//! ring grooves and keyways that apply to a shaft's or a bore's face, or to
//! a diameter, each with its sizes, the size By Diameter takes and the
//! values a `shaft_groove` feature reads from the table. The Shaft Groove
//! panel fills its fields from it. See
//! `reference/holes-machine-elements.md`, "Shaft grooves".

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::features::shaft_groove::{no_size_for, tables};
use mitcad_model::features::{GrooveKind, GrooveStandard, KeyFit, Seat};
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::topo::FaceName;

/// A shaft's side or a bore's wall.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PickedFace {
    body: BodyUid,
    face: FaceName,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ShaftGrooveSizesQuery {
    /// The face the groove goes into; its diameter, and whether it is a
    /// bore, are read from it.
    #[serde(default)]
    face: Option<PickedFace>,
    /// The face's component (the active one without it).
    #[serde(default)]
    component: Option<ComponentUid>,
    /// Without a face: the diameter, mm.
    #[serde(default)]
    diameter: Option<f64>,
    /// Without a face: a bore's diameter (a shaft's when left out).
    #[serde(default)]
    hole: bool,
    /// Only this kind's standards.
    #[serde(default)]
    kind: Option<GrooveKind>,
    /// Only this standard.
    #[serde(default)]
    standard: Option<GrooveStandard>,
}

/// A value of the tables without the noise of the inches' conversion.
fn clean(value: f64) -> f64 {
    (value * 1.0e6).round() / 1.0e6
}

/// The sizes of a ring's standard.
fn rings_json(standard: GrooveStandard) -> Vec<Value> {
    tables::rings(standard)
        .iter()
        .map(|r| {
            json!({
                "size": r.size,
                "label": tables::size_label(standard, r.size),
                "from": r.from,
                "to": r.to,
                "ring_thickness": r.thickness,
                "width": r.width,
                "width_tolerance": r.width_class,
                "diameter": r.bottom,
                "diameter_tolerance": r.bottom_class,
                "margin": r.margin,
            })
        })
        .collect()
}

/// The sizes of a key's standard, their depths in a shaft or a hub of
/// `diameter`.
fn keys_json(standard: GrooveStandard, diameter: f64, hole: bool) -> Vec<Value> {
    tables::keys(standard)
        .iter()
        .map(|k| {
            json!({
                "size": clean(k.width),
                "label": tables::size_label(standard, k.width),
                "over": clean(k.over),
                "to": clean(k.to),
                "height": clean(k.height),
                "width": clean(k.width),
                "depth": clean(k.depth(diameter, hole)),
                "depth_tolerance": k.depth_tolerance,
                "lengths": tables::key_lengths(k),
            })
        })
        .collect()
}

/// The query's answer.
pub(crate) fn shaft_groove_sizes_json<K: Kernel>(
    document: &Document<K>,
    query: &ShaftGrooveSizesQuery,
) -> Result<Value, ApiError> {
    let (diameter, hole, length) = match (&query.face, query.diameter) {
        (Some(_), Some(_)) => {
            return Err(ApiError(
                "give the face or the diameter, not both".to_owned(),
            ));
        }
        (Some(face), None) => {
            let seat = Seat {
                shaft: mitcad_model::features::GeomRef::Face {
                    body: face.body,
                    face: face.face.clone(),
                },
                link: None,
                offset: None,
                flip: false,
                near: None,
            };
            let component = query.component.unwrap_or(document.active_component());
            let frame = document.seat_frame(&seat, component).map_err(ApiError)?;
            (frame.diameter, frame.hole, Some(frame.length))
        }
        (None, Some(diameter)) if diameter.is_finite() && diameter > 0.0 => {
            (diameter, query.hole, None)
        }
        (None, Some(_)) => {
            return Err(ApiError(
                "the diameter must be greater than zero".to_owned(),
            ));
        }
        (None, None) => {
            return Err(ApiError(
                "give the face of a shaft or a bore, or a diameter".to_owned(),
            ));
        }
    };
    let standards: Vec<Value> = GrooveStandard::ALL
        .into_iter()
        .filter(|s| s.fits(hole) && query.standard.is_none_or(|only| only == *s))
        .filter(|s| match query.kind {
            None => true,
            Some(GrooveKind::RetainingRing) => s.is_ring(),
            Some(GrooveKind::Keyway) => !s.is_ring(),
            Some(GrooveKind::Custom) => false,
        })
        .map(|standard| {
            let (kind, found, sizes) = if standard.is_ring() {
                (
                    GrooveKind::RetainingRing,
                    tables::ring_for(standard, diameter).map(|r| r.size),
                    rings_json(standard),
                )
            } else {
                (
                    GrooveKind::Keyway,
                    tables::key_for(standard, diameter).map(|k| clean(k.width)),
                    keys_json(standard, diameter, hole),
                )
            };
            json!({
                "standard": standard,
                "name": standard.name(),
                "kind": kind,
                // The size By Diameter takes, or why it finds none.
                "by_diameter": found,
                "message": no_size_for(standard, diameter, hole),
                "sizes": sizes,
            })
        })
        .collect();
    let class = |fit: KeyFit| fit.class(hole);
    Ok(json!({
        "diameter": diameter,
        "hole": hole,
        "length": length,
        "standards": standards,
        // The width's tolerance class of each fit of a DIN 6885-1 keyway.
        "fits": {
            "normal": class(KeyFit::Normal),
            "tight": class(KeyFit::Tight),
            "free": class(KeyFit::Free),
        },
    }))
}
