// SPDX-License-Identifier: MIT
//! How a body is printed, and the print queries that check it, for the two
//! that ask whether it can be: `design_review`'s print rules and the
//! Manufacturing Check of a 3D printed component (mitcad#7292). Both ask
//! the same questions of the same body in the same placement, so that one
//! design has one answer.

use serde_json::{Value, json};

use super::ApiError;
use super::prelude::*;
use super::print::PrintLocal;
use mitcad_model::ids::{BodyUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, EffectivePrint, InstanceView, PrintOrientation, PrintTarget};

/// The nozzle a print is checked for when no printer names one, mm.
pub(super) const NOZZLE: f64 = 0.4;

/// A body as it is printed: in its first shown placement (else its first,
/// else where it was modeled), as Print Analysis takes it, with the
/// settings, the plate and the bed face or direction it has there.
pub(super) struct Printed {
    pub path: Vec<OccurrenceUid>,
    pub settings: EffectivePrint,
    pub bed: Option<PrintOrientation>,
    pub plate: Option<usize>,
}

impl Printed {
    pub fn of<K: Kernel>(doc: &Document<K>, instances: &[InstanceView], body: BodyUid) -> Self {
        // Occurrence settings and occurrence-assigned plates belong to the
        // placement's path.
        let first = instances.iter().find(|instance| instance.body == body);
        let path = instances
            .iter()
            .find(|instance| instance.body == body && instance.visible)
            .or(first)
            .map_or(&[][..], |instance| instance.path.as_slice())
            .to_vec();
        Self {
            settings: doc.effective_print(&PrintTarget::Body(body, Some(path.clone()))),
            // A print bed face, or a direction (mitcad#2910).
            bed: doc.print_orientation(body),
            plate: doc.plate_of_body(body, Some(&path)),
            path,
        }
    }

    /// A positive number of its settings.
    pub fn number(&self, key: &str) -> Option<f64> {
        self.settings
            .value(key)
            .and_then(|value| match value {
                mitcad_model::print_keys::Value::Number(value) => Some(value),
                _ => None,
            })
            .filter(|value| *value > 0.0)
    }

    pub fn nozzle(&self) -> f64 {
        self.number("nozzle_diameter").unwrap_or(NOZZLE)
    }

    /// The `print_overhangs` query of the body as it lies on the bed; the
    /// angle is the query's own default when not given.
    pub fn overhang_request<K: Kernel>(
        &self,
        doc: &Document<K>,
        body: BodyUid,
        angle: Option<f64>,
    ) -> Value {
        let mut request = json!({"query": "print_overhangs", "bodies": [body]});
        if let Some(angle) = angle {
            request["angle"] = json!(angle);
        }
        match &self.bed {
            Some(PrintOrientation::Face(face)) => {
                request["bed_face"] = json!({"body": body, "face": face});
            }
            // A direction, where the body is analysed from (its first shown
            // placement).
            Some(PrintOrientation::Down(down)) => {
                let placement = doc.print_placements(&[body])[0];
                request["down"] = json!(placement.apply_vector(*down));
            }
            None => {}
        }
        request
    }
}

/// The bodies printed in place with a component's own bodies: those on the
/// same plates, and for bodies on no plate the others on none that a bed
/// face or a printer prepares for printing, as `design_review` groups them.
pub(super) fn printed_together<K: Kernel>(
    doc: &Document<K>,
    instances: &[InstanceView],
    printed: &[Printed],
    own: &[BodyUid],
) -> Vec<BodyUid> {
    doc.printed_bodies(None)
        .into_iter()
        .filter(|body| {
            own.contains(body) || {
                let other = Printed::of(doc, instances, *body);
                printed.iter().any(|p| p.plate == other.plate)
                    && (other.plate.is_some()
                        || other.bed.is_some()
                        || other.settings.printer.is_some())
            }
        })
        .collect()
}

/// The thinnest wall a nozzle prints: two lines.
pub(super) fn printed_wall(nozzle: f64) -> f64 {
    2.0 * nozzle
}

/// The `print_thickness` query of a body for walls under `minimum`.
pub(super) fn wall_request(body: BodyUid, minimum: f64, triangles: bool) -> Value {
    json!({"query": "print_thickness", "bodies": [body], "minimum": minimum,
           "triangles": triangles})
}

/// Asks a query of the document.
pub(super) fn asked<K: Kernel>(doc: &Document<K>, request: &Value) -> Result<Value, ApiError> {
    serde_json::from_str(&doc.query(&request.to_string())?).map_err(|e| ApiError(e.to_string()))
}

/// Whether a `print_overhangs` answer has an overhang.
pub(super) fn has_overhang(answer: &Value) -> bool {
    answer["overhang_area"]
        .as_f64()
        .is_some_and(|area| area > 1e-6)
}

/// Whether a `print_thickness` answer has a wall under its minimum.
pub(super) fn has_thin_wall(answer: &Value) -> bool {
    answer["thin_triangles"].as_u64().is_some_and(|n| n > 0)
}
