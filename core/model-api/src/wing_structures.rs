// SPDX-License-Identifier: MIT
//! Wing Structures (mitcad#7196, `docs/wings.md`): the query
//! `wing_structure_info`, a structure's ribs, spars and what does not fit,
//! of a feature or of a definition that is no feature yet, and what the
//! answers of other queries and commands say of a wing that is only a
//! structure's reference. See `reference/solid-features.md`, "Wing
//! Structure".

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::features::wing::sections::{self, Inputs};
use mitcad_model::features::wing_structure::fit::{Fit, Rib, SparBody, drawn};
use mitcad_model::features::wing_structure::parts::{
    RibModeDef, SparSectionDef, StructureOutput, StructureSides,
};
use mitcad_model::features::wing_structure::source::Site;
use mitcad_model::features::wing_structure::{WingStructureDef, ids, shown_axis};
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::notice::{FeatureError, NoticePlace};
use mitcad_model::{Document, REFERENCE_WING, StructureFit};
use mitcad_wing::checks::Finding;
use mitcad_wing::layout::Plane;
use mitcad_wing::openings::Opening;
use mitcad_wing::{Boundary, CutoutKind, Refusal, RibMode, RibOrigin};

/// What the answer always says of itself.
const NOTE: &str = "These are checks of geometric fit. They do not say that the wing is strong \
                    enough.";

/// The `wing_structure_info` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WingStructureInfoQuery {
    /// A Wing Structure of the timeline; beside `def` the one being edited,
    /// whose parameters the definition's values are.
    #[serde(default)]
    uid: Option<FeatureUid>,
    /// A definition as `add_feature` takes it (a panel's).
    #[serde(default)]
    def: Option<Value>,
}

/// The document's method of this module, as an extension trait
/// (mitcad#777).
pub(super) trait WingStructuresOps {
    /// Adds `left_out` (each body with its name and why) to an answer that
    /// covers every body but these.
    fn tell_left_out(&self, bodies: &[BodyUid], answer: &mut Value);

    /// A body left out of an answer or a file: `body`, `name` and `reason`,
    /// and what `mark_reference` adds.
    fn left_out_row(&self, body: BodyUid, reason: &str) -> Value;

    /// Marks the row of a wing that is only its structure's `reference`,
    /// with the structure's name (`reference_of`) when it is in this design.
    fn mark_reference(&self, body: BodyUid, row: &mut Value);
}

impl<K: Kernel> WingStructuresOps for Document<K> {
    fn tell_left_out(&self, bodies: &[BodyUid], answer: &mut Value) {
        if bodies.is_empty() {
            return;
        }
        answer["left_out"] = bodies
            .iter()
            .map(|uid| self.left_out_row(*uid, REFERENCE_WING))
            .collect();
    }

    fn left_out_row(&self, body: BodyUid, reason: &str) -> Value {
        let mut row = json!({"body": body, "name": self.body_name(body), "reason": reason});
        self.mark_reference(body, &mut row);
        row
    }

    fn mark_reference(&self, body: BodyUid, row: &mut Value) {
        if !self.is_reference_body(body) {
            return;
        }
        row["reference"] = json!(true);
        if let Some(structure) = self.reference_structure(body) {
            row["reference_of"] = json!(structure);
        }
    }
}

/// A definition of the query, with or without its `type`.
fn read_def(def: &Value) -> Result<WingStructureDef<ValueInput>, ApiError> {
    let mut def = def.clone();
    let kind = def.as_object_mut().and_then(|def| def.remove("type"));
    if kind.is_some_and(|kind| kind != WingStructureDef::<()>::TYPE) {
        return Err(ApiError(
            "the definition is not a wing structure's".to_owned(),
        ));
    }
    serde_json::from_value(def).map_err(|e| ApiError(format!("def: {e}")))
}

/// The definition's values, as the feature of it would read them.
fn values_of<K: Kernel>(
    doc: &Document<K>,
    owner: Option<FeatureUid>,
    def: &WingStructureDef<ValueInput>,
) -> Result<Result<WingStructureDef<f64>, String>, ApiError> {
    let mut parameters =
        mitcad_model::internal::print_fits::evaluation_parameters(doc.parameters())
            .map_err(|e| ApiError(e.to_string()))?;
    // (A name that cannot be given is told by the value that uses it.)
    let _ = def.map_params(&mut |slot, input| sections::give_name(&mut parameters, slot, input));
    let inputs = Inputs {
        parameters: &parameters,
        owner,
        stored: None,
    };
    Ok(def.map_params(&mut |slot, input| inputs.value(slot, input)))
}

/// Why there is no wing or no structure, in an answer: `error`, the sentence
/// a person reads, with `error_detail` and `places` where there are some, as
/// a refused command has them (`reference/core.md`, "Errors").
pub(super) fn tell_error(error: &str, answer: &mut Value) {
    let error = FeatureError::from_text(error);
    answer["error"] = json!(error.message);
    if !error.detail.is_empty() {
        answer["error_detail"] = json!(error.detail);
    }
    if !error.places.is_empty() {
        answer["places"] = json!(error.places);
    }
}

/// Why there is no structure, with what of the definition it is about as a
/// finding has it: `spars`, `ribs` (the rib groups) and `rib`.
fn tell_refusal(why: &Refusal, answer: &mut Value) {
    tell_error(&why.message, answer);
    let ids = |prefix: char, numbers: &[u32]| -> Vec<String> {
        numbers.iter().map(|n| format!("{prefix}{n}")).collect()
    };
    if !why.spars.is_empty() {
        answer["spars"] = json!(ids('s', &why.spars));
    }
    if !why.groups.is_empty() {
        answer["ribs"] = json!(ids('r', &why.groups));
    }
    if let Some(rib) = why.rib {
        answer["rib"] = json!(rib.to_string());
    }
}

/// The `wing_structure_info` query. Values that make no structure are its
/// answer's `error`, as a panel asks while they are typed.
pub(super) fn info_json<K: Kernel>(
    doc: &Document<K>,
    query: &WingStructureInfoQuery,
) -> Result<Value, ApiError> {
    let own = query
        .uid
        .map(|uid| {
            let entry = doc
                .feature(uid)
                .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
            match &entry.def {
                FeatureDef::WingStructure(def) => Ok(def),
                _ => Err(ApiError(format!("{} is not a wing structure", entry.name))),
            }
        })
        .transpose()?;
    let values = match (own, &query.def) {
        (_, Some(def)) => values_of(doc, query.uid, &read_def(def)?)?,
        (Some(own), None) => own.map_params(&mut |_, id| {
            doc.parameters()
                .value(*id)
                .ok_or_else(|| "a value of the wing structure is missing".to_owned())
        }),
        (None, None) => {
            return Err(ApiError(
                "wing_structure_info takes a wing structure's uid or a definition".to_owned(),
            ));
        }
    };
    let fitted = values
        .map_err(Refusal::from)
        .and_then(|values| Ok((doc.wing_structure_fit(&values)?, values)));
    let (fit, values) = match fitted {
        Ok(fitted) => fitted,
        Err(error) => {
            let mut answer = json!({});
            tell_refusal(&error, &mut answer);
            return Ok(answer);
        }
    };
    let mut info = described(&fit, &values);
    // The bodies there are now, of the feature as it is.
    if let (Some(uid), None) = (query.uid, &query.def)
        && values.output != StructureOutput::Joined
    {
        for list in ["ribs", "spars"] {
            for part in info[list].as_array_mut().into_iter().flatten() {
                tell_body(doc, uid, part);
            }
        }
    }
    Ok(info)
}

/// The uid of a rib's or a spar's bodies beside their numbers, where the
/// body is there at the marker.
fn tell_body<K: Kernel>(doc: &Document<K>, uid: FeatureUid, part: &mut Value) {
    if let Some(members) = part.get_mut("members").and_then(Value::as_array_mut) {
        for member in members {
            tell_body(doc, uid, member);
        }
        return;
    }
    let body = part["body"]
        .as_u64()
        .and_then(|number| u32::try_from(number).ok())
        .map(|number| BodyUid::new(uid, number))
        .filter(|body| doc.body_shape(*body).is_some());
    if let Some(body) = body {
        part["uid"] = json!(body);
    }
}

fn described(fit: &StructureFit, values: &WingStructureDef<f64>) -> Value {
    let halves = || fit.structure.halves.iter().zip(&fit.sites);
    let ribs: Vec<Value> = halves()
        .flat_map(|(half, site)| {
            let panels = &fit.panels;
            half.ribs
                .iter()
                .map(move |rib| rib_json(rib, half, site, panels))
        })
        .collect();
    let spars: Vec<Value> = values
        .spars
        .iter()
        .filter_map(|spar| {
            let number = ids::spar_number(&spar.id).ok()?;
            let members: Vec<Value> = halves()
                .flat_map(|(half, site)| {
                    half.spars
                        .iter()
                        .filter(move |body| body.member.spar == number)
                        .map(move |body| member_json(body, half, site))
                })
                .collect();
            let clearance = spar.clearance.unwrap_or(0.0);
            Some(json!({
                "id": spar.id,
                "name": ids::spar_name(spar),
                "material": spar.material,
                "section": spar.section,
                "cutout": spar.cutout.kind,
                "clearance": clearance,
                "opening": opening_size(&spar.section, clearance),
                "members": members,
            }))
        })
        .collect();
    // What the overrides are told with lies on the first half.
    let whole = fit
        .sites
        .first()
        .map(|site| (&fit.structure.findings, site))
        .into_iter();
    let findings: Vec<Value> = halves()
        .map(|(half, site)| (&half.findings, site))
        .chain(whole)
        .flat_map(|(findings, site)| findings.iter().map(move |one| finding_json(one, site)))
        .collect();
    let unresolved: Vec<Value> = fit
        .structure
        .unresolved
        .iter()
        .map(|one| {
            let choices: Vec<String> = one.choices.iter().map(ToString::to_string).collect();
            let mut told = json!({"rib": one.rib, "of": one.of, "choices": choices});
            if one.excluded {
                told["excluded"] = json!(true);
            }
            told
        })
        .collect();
    let bodies: usize = halves().map(|(half, _)| half.spars.len()).sum();
    let openings: usize = halves()
        .flat_map(|(half, _)| &half.ribs)
        .map(|rib| rib.openings.len())
        .sum();
    json!({
        "counts": {"ribs": ribs.len(), "spars": bodies, "openings": openings},
        "ribs": ribs,
        "spars": spars,
        "findings": findings,
        "unresolved": unresolved,
        "sides": match fit.structure.halves.as_slice() {
            [_, _] => json!(StructureSides::Both),
            [one] if one.half.mirrored => json!(StructureSides::Mirrored),
            _ => json!(StructureSides::First),
        },
        "note": NOTE,
    })
}

/// A line in a plane of the wing's, in the component's coordinates.
fn placed(site: &Site, plane: &Plane, line: Vec<[f64; 2]>) -> Vec<[f64; 3]> {
    line.into_iter()
        .map(|at| site.point(plane.point(at)))
        .collect()
}

/// `panels`: the numbers of the wing's.
fn rib_json(rib: &Rib, half: &Fit, site: &Site, panels: &[u32]) -> Value {
    let place = &rib.place;
    let plane = &rib.outline.plane;
    let key = place.key;
    let openings: Vec<Value> = rib
        .openings
        .iter()
        .map(|opening| opening_json(opening, plane, site))
        .collect();
    let mut value = json!({
        "key": key.to_string(),
        "name": rib.name,
        "body": place.body,
        "group": format!("r{}", key.group),
        "mirrored": half.half.mirrored,
        "thickness": rib.shape.thickness,
        "material": rib.material,
        "mode": match rib.shape.mode {
            RibMode::Flat => RibModeDef::Flat,
            RibMode::Conforming => RibModeDef::Conforming,
        },
        "at": place.station,
        "plane": {
            "origin": site.point(rib.seat.at),
            "x_axis": site.vector(plane.x_axis),
            "y_axis": site.vector(plane.y_axis),
            "normal": site.vector(rib.seat.normal),
        },
        "edge_excess": rib.outline.edge_excess,
        "outline": placed(site, plane, drawn(&rib.outline.segments)),
        "openings": openings,
    });
    // The panel it lies in, of a boundary the inner one; none for the ribs
    // at the ends.
    if !matches!(
        key.origin,
        RibOrigin::Boundary(Boundary::Root | Boundary::Tip)
    ) && let Some(panel) = panels.get(place.panel)
    {
        value["panel"] = json!(format!("p{panel}"));
    }
    if let Some(within) = place.within {
        value["of"] = json!(within.of);
        value["between"] = json!(within.between.map(|end| end.to_string()));
        value["share"] = json!(within.share);
    }
    value
}

fn opening_json(opening: &Opening, plane: &Plane, site: &Site) -> Value {
    let kind = match opening.kind {
        CutoutKind::Hole => "hole",
        CutoutKind::SlotAbove => "slot_above",
        CutoutKind::SlotBelow => "slot_below",
        CutoutKind::RecessUpper => "recess_upper",
        CutoutKind::RecessLower => "recess_lower",
        CutoutKind::None => "none",
    };
    json!({
        "spar": format!("s{}", opening.spar),
        "type": kind,
        "outline": placed(site, plane, drawn(&opening.outline)),
    })
}

fn member_json(body: &SparBody, half: &Fit, site: &Site) -> Value {
    let axis: Vec<[f64; 3]> = shown_axis(&body.member)
        .into_iter()
        .map(|at| site.point(at))
        .collect();
    let mut value = json!({
        "key": body.key(half.half.mirrored),
        "name": body.name,
        "body": body.body,
        "mirrored": half.half.mirrored,
        "axis": axis,
    });
    if body.member.panel != 0 {
        value["panel"] = json!(format!("p{}", body.member.panel));
    }
    value
}

/// A member's section with the clearance on every side; what an opening for
/// it measures square to its axis.
fn opening_size(section: &SparSectionDef<f64>, clearance: f64) -> Value {
    let grown = |size: f64| size + 2.0 * clearance;
    match section {
        SparSectionDef::Rod { diameter } | SparSectionDef::Tube { diameter, .. } => {
            json!({"diameter": grown(*diameter)})
        }
        SparSectionDef::Rectangle { width, height }
        | SparSectionDef::RectangularTube { width, height, .. } => {
            json!({"width": grown(*width), "height": grown(*height)})
        }
        SparSectionDef::SquareTube { width, .. } => {
            json!({"width": grown(*width), "height": grown(*width)})
        }
        SparSectionDef::UpperCap { width, thickness }
        | SparSectionDef::LowerCap { width, thickness } => {
            json!({"width": grown(*width), "thickness": grown(*thickness)})
        }
        // Its height is the wing's where it goes through the rib.
        SparSectionDef::Web { thickness, .. } => json!({"thickness": grown(*thickness)}),
    }
}

fn finding_json(finding: &Finding, site: &Site) -> Value {
    let spars: Vec<String> = finding
        .spars
        .iter()
        .map(|number| format!("s{number}"))
        .collect();
    let places: Vec<NoticePlace> = finding
        .points
        .iter()
        .map(|at| NoticePlace::point(site.point(*at)))
        .collect();
    let mut value = json!({
        "kind": finding.kind.name(),
        "message": finding.message,
        "spars": spars,
        "places": places,
    });
    if let Some(rib) = finding.rib {
        value["rib"] = json!(rib.to_string());
    }
    if let Some(amount) = finding.amount {
        value["amount"] = json!(amount);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The clearance is on both sides of a section: 12 mm and 0.15 mm are an
    /// opening of 12.3 mm.
    #[test]
    fn an_opening_is_the_section_with_its_clearance_on_every_side() {
        let near = |value: &Value, wanted: f64| {
            let value = value.as_f64().unwrap();
            assert!((value - wanted).abs() < 1e-9, "{value} {wanted}");
        };
        let tube = SparSectionDef::Tube {
            diameter: 12.0,
            wall: 1.0,
        };
        near(&opening_size(&tube, 0.15)["diameter"], 12.3);
        let bar = SparSectionDef::Rectangle {
            width: 5.0,
            height: 8.0,
        };
        let size = opening_size(&bar, 0.25);
        near(&size["width"], 5.5);
        near(&size["height"], 8.5);
        let square = SparSectionDef::SquareTube {
            width: 6.0,
            wall: 1.0,
        };
        near(&opening_size(&square, 0.0)["height"], 6.0);
    }

    /// The detail for agents is a field of its own, not a tail of the
    /// sentence; a plain sentence has none.
    #[test]
    fn a_failure_is_told_in_a_sentence_and_its_detail_apart() {
        let mut answer = json!({});
        let error = mitcad_model::notice::said("two spars have the same id", "two spars are s1");
        tell_error(&error, &mut answer);
        assert_eq!(
            answer,
            json!({"error": "two spars have the same id", "error_detail": "two spars are s1"})
        );
        let mut answer = json!({});
        tell_error("the wing has no span", &mut answer);
        assert_eq!(answer, json!({"error": "the wing has no span"}));
    }

    /// What an error is about is beside it, in the ids that the definition
    /// has.
    #[test]
    fn a_refusal_names_the_spar_and_the_rib_it_is_about() {
        let why = || Refusal::from("it does not fit".to_owned());
        let told = |why: &Refusal| {
            let mut answer = json!({});
            tell_refusal(why, &mut answer);
            answer
        };
        assert_eq!(told(&why()), json!({"error": "it does not fit"}));
        assert_eq!(
            told(&Refusal::spar(why(), 2)),
            json!({"error": "it does not fit", "spars": ["s2"]})
        );
        let rib = "r3:p1.2".parse().unwrap();
        assert_eq!(
            told(&Refusal::group(Refusal::rib(why(), rib), 3)),
            json!({"error": "it does not fit", "ribs": ["r3"], "rib": "r3:p1.2"})
        );
    }

    /// A definition of another feature is refused; one without its type is
    /// taken.
    #[test]
    fn only_a_wing_structures_definition_is_read() {
        let ribs = json!([{"id": "r1", "thickness": 2,
                           "distribution": {"type": "count", "count": 3}}]);
        let def = read_def(&json!({"source": "F1", "ribs": ribs})).unwrap();
        assert_eq!(def.ribs.len(), 1);
        assert!(read_def(&json!({"type": "wing_structure", "source": "F1", "ribs": ribs})).is_ok());
        assert!(read_def(&json!({"type": "wing", "source": "F1", "ribs": ribs})).is_err());
    }
}
