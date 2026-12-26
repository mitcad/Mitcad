// SPDX-License-Identifier: MIT
//! The `hole_sizes` query (mitcad#903): the clearance holes of ISO 273 and
//! the head recesses (counterbore, countersink, counterdrill) of the ISO
//! metric screw sizes, from `core/model-leaves/data/hole_sizes.json`, which the
//! Hole panel fills its fields from; with a thread's `major` diameter, also
//! a tapped hole's countersink, and with its `thread` the screw size its
//! counterbore and counterdrill come from (mitcad#980). For printed parts
//! (mitcad#1518) each size also has its ISO 4032 nut and the nut's hex
//! pocket (with the table's clearance or `nut_clearance`), and the sizes of
//! the heat-set insert series their insert's hole (M2 to M10 and the inch
//! 1/4 and 3/8, with each Fit's hole, mitcad#3865). The sizes M4 to M10
//! also have their blind rivet nut (`rivet_nut`, mitcad#4346): the
//! mounting hole, the body, the flat and reduced heads and the grips.
//!
//! Inch screws (mitcad#3034): `family` `inch` lists their sizes (ASME
//! B18.2.8's clearance holes, ASME B18.3's socket head counterbores and
//! 82-degree flat head countersinks), `all` both standards' sizes; a size
//! names its own (`1/4`, `1/4-20`, `#10`, `1-1/8-7`), and a tapped hole's
//! Unified thread takes the inch screw of its size (mitcad#3078: to 2 in,
//! the socket heads past the clearance holes' end at 1 1/2 too).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::features::ThreadStandard;
use mitcad_model::features::hole_sizes::{
    self, COUNTERSINK_ANGLE_DEGREES, ClearanceFit, ClearanceSize, InchSize, InsertHole, RivetNut,
    RivetNutHead, ScrewFamily, ScrewSize,
};

/// Which screw standard's sizes the answer lists (mitcad#3034).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Families {
    #[default]
    Metric,
    Inch,
    All,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HoleSizesQuery {
    /// One size (`M6`, `1/4`); every size of `family` when left out.
    #[serde(default)]
    size: Option<String>,
    /// The sizes listed (mitcad#3034): `metric` (when left out), `inch` or
    /// `all`; ignored with a `size`, which names its own.
    #[serde(default)]
    family: Families,
    /// A thread's major diameter (mm): the answer has its tapped hole's
    /// countersink too.
    #[serde(default)]
    major: Option<f64>,
    /// A tapped hole's thread (mitcad#980): the answer has its tapped
    /// hole's countersink (from the size's major diameter, unless `major`
    /// is given), the screw size of its nominal diameter and its bore.
    #[serde(default)]
    thread: Option<TappedThread>,
    /// A nut pocket's clearance over its nut (mm, on the width across flats
    /// and on the depth, mitcad#1518); the table's when left out.
    #[serde(default)]
    nut_clearance: Option<f64>,
}

/// A thread as the `thread_sizes` query names it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TappedThread {
    #[serde(default)]
    standard: ThreadStandard,
    size: String,
    /// `M6x1`: the bore (`thread_bore`) is its basic minor diameter.
    #[serde(default)]
    designation: Option<String>,
}

fn size_json(size: &ScrewSize, nut_clearance: f64) -> Value {
    let mut entry = json!({
        "size": size.size,
        "family": ScrewFamily::Metric,
        "diameter": size.diameter,
        "clearance": {
            "fine": size.clearance_hole(ClearanceFit::Fine),
            "normal": size.clearance_hole(ClearanceFit::Normal),
            "coarse": size.clearance_hole(ClearanceFit::Coarse),
        },
    });
    if let Some((diameter, depth)) = size.counterbore {
        entry["counterbore"] = json!({"diameter": diameter, "depth": depth});
        // A counterdrill as the counterbore, its cone at 90 degrees.
        entry["counterdrill"] = json!({"diameter": diameter, "depth": depth,
                                       "angle": COUNTERSINK_ANGLE_DEGREES});
    }
    if let Some(diameter) = size.countersink {
        entry["countersink"] = json!({"diameter": diameter, "angle": COUNTERSINK_ANGLE_DEGREES});
    }
    if let Some(head) = size.iso_10642_head {
        entry["iso_10642_head"] = json!(head);
    }
    if let Some(sink) = size.iso_15065 {
        entry["iso_15065"] = json!(sink);
    }
    // Printed parts (mitcad#1518): the nut, its pocket and an insert's hole.
    let (across_flats, height) = size.nut;
    entry["nut"] = json!({"across_flats": across_flats, "height": height});
    let (across_flats, depth) = size.nut_pocket(nut_clearance);
    entry["nut_pocket"] = json!({"across_flats": across_flats, "depth": depth});
    if let Some((across_flats, height)) = size.thin_nut {
        entry["thin_nut"] = json!({"across_flats": across_flats, "height": height});
    }
    if let Some((across_flats, depth)) = size.thin_nut_pocket(nut_clearance) {
        entry["thin_nut_pocket"] = json!({"across_flats": across_flats, "depth": depth});
    }
    if let Some(insert) = size.insert {
        entry["insert"] = insert_json(&insert);
    }
    // A blind rivet nut's mounting hole, heads and grips (mitcad#4346).
    if let Ok(nut) = hole_sizes::rivet_nut(&size.size) {
        entry["rivet_nut"] = rivet_nut_json(nut);
    }
    entry
}

/// A blind rivet nut (mitcad#4346): its mounting hole, body, flat and
/// reduced head and grip ranges, mm.
fn rivet_nut_json(nut: &RivetNut) -> Value {
    let head = |head: RivetNutHead| {
        let (diameter, height) = nut.head(head);
        json!({"diameter": diameter, "height": height})
    };
    json!({
        "hole": nut.hole,
        "body": nut.body,
        "flat_head": head(RivetNutHead::Flat),
        "reduced_head": head(RivetNutHead::Reduced),
        "grips": nut
            .grips
            .iter()
            .map(|g| json!({"name": g.name(), "min": g.min, "max": g.max, "length": g.length}))
            .collect::<Vec<_>>(),
    })
}

/// A heat-set insert's hole (mitcad#1518): the published diameter, the
/// depth and the insert's length, and the hole of each Fit (mitcad#3865).
fn insert_json(insert: &InsertHole) -> Value {
    json!({
        "diameter": insert.diameter,
        "depth": insert.depth,
        "length": insert.length,
        "fits": {
            "fine": insert.hole(ClearanceFit::Fine),
            "normal": insert.hole(ClearanceFit::Normal),
            "coarse": insert.hole(ClearanceFit::Coarse),
        },
    })
}

/// An inch size's entry (mitcad#3034), as a metric size's, in mm: its
/// countersink at 82 degrees, its counterdrill's cone at 90 as a metric
/// one's; no nut, and an insert for 1/4 and 3/8 only (mitcad#3865). Over 1
/// in (mitcad#3078) a size has only the
/// recesses its tables give (1 1/8 no counterbore), and a socket head size
/// past the clearance holes' end (a tapped hole's `thread_size`: 1 3/4, 2)
/// no `clearance`.
fn inch_json(size: &InchSize) -> Value {
    let mut entry = json!({
        "size": size.size,
        "family": ScrewFamily::Inch,
        "diameter": size.diameter,
    });
    if let Some([fine, normal, coarse]) = size.clearance {
        entry["clearance"] = json!({"fine": fine, "normal": normal, "coarse": coarse});
    }
    if let Some((diameter, depth)) = size.counterbore {
        entry["counterbore"] = json!({"diameter": diameter, "depth": depth});
        entry["counterdrill"] = json!({"diameter": diameter, "depth": depth,
                                       "angle": COUNTERSINK_ANGLE_DEGREES});
    }
    if let Some(diameter) = size.countersink {
        entry["countersink"] = json!({"diameter": diameter,
                                      "angle": ScrewFamily::Inch.countersink_angle()});
    }
    if let Some(insert) = size.insert {
        entry["insert"] = insert_json(&insert);
    }
    entry
}

/// A screw standard's fits with their names (Close and Loose for an inch
/// screw's).
fn fits_json(family: ScrewFamily) -> Vec<Value> {
    ClearanceFit::ALL
        .into_iter()
        .map(|fit| json!({"fit": fit, "title": fit.title_in(family)}))
        .collect()
}

pub(super) fn hole_sizes_json(query: &HoleSizesQuery) -> Result<Value, ApiError> {
    let nut_clearance = query
        .nut_clearance
        .unwrap_or_else(hole_sizes::nut_clearance);
    if !(nut_clearance.is_finite() && nut_clearance >= 0.0) {
        return Err(ApiError(format!(
            "a nut pocket's clearance must not be negative, got {nut_clearance}"
        )));
    }
    let entry = |size: &ScrewSize| size_json(size, nut_clearance);
    let metric = || hole_sizes::sizes().iter().map(entry);
    let inch = || hole_sizes::inch_sizes().iter().map(inch_json);
    // The standard of the answer's fits and default size: a size's own, or
    // the one listed (metric for both).
    let (sizes, family): (Vec<Value>, ScrewFamily) = match &query.size {
        Some(size) => match hole_sizes::clearance_lookup(size).map_err(ApiError)? {
            ClearanceSize::Metric(size) => (vec![entry(size)], ScrewFamily::Metric),
            ClearanceSize::Inch(size) => (vec![inch_json(size)], ScrewFamily::Inch),
        },
        None => match query.family {
            Families::Metric => (metric().collect(), ScrewFamily::Metric),
            Families::Inch => (inch().collect(), ScrewFamily::Inch),
            Families::All => (metric().chain(inch()).collect(), ScrewFamily::Metric),
        },
    };
    let families: Vec<Value> = ScrewFamily::ALL
        .into_iter()
        .map(|family| {
            json!({"family": family, "title": family.title(), "fits": fits_json(family),
                   "default_size": family.default_size()})
        })
        .collect();
    let [clearance, counterbore, head, countersink] = hole_sizes::sources();
    let [nut, insert] = hole_sizes::printed_sources();
    let [inch_clearance, inch_counterbore, inch_head] = hole_sizes::inch_sources();
    let mut answer = json!({
        "sizes": sizes,
        "family": family,
        "families": families,
        "fits": fits_json(family),
        "default_fit": ClearanceFit::default(),
        "default_size": family.default_size(),
        "nut_clearance": nut_clearance,
        "standards": {
            "clearance": clearance,
            "counterbore": counterbore,
            "countersink_head": head,
            "countersink": countersink,
            "nut": nut,
            "thin_nut": hole_sizes::thin_nut_source(),
            "insert": insert,
            "rivet_nut": hole_sizes::rivet_nut_source(),
            "inch": {
                "clearance": inch_clearance,
                "counterbore": inch_counterbore,
                "countersink_head": inch_head,
            },
        },
    });
    let mut major = query.major;
    if let Some(thread) = &query.thread {
        if let Some(size) = hole_sizes::of_thread(thread.standard, &thread.size) {
            answer["thread_size"] = entry(size);
        }
        // A Unified thread's inch screw (mitcad#3034).
        if let Some(size) = hole_sizes::inch_of_thread(thread.standard, &thread.size) {
            answer["thread_size"] = inch_json(size);
        }
        let designation = thread.designation.as_deref().unwrap_or_default();
        if let Some(bore) = hole_sizes::thread_bore(thread.standard, designation) {
            answer["thread_bore"] = json!(bore);
        }
        if major.is_none() {
            major = hole_sizes::thread_major(thread.standard, &thread.size);
        }
    }
    if let Some(major) = major {
        if !(major.is_finite() && major > 0.0) {
            return Err(ApiError(format!(
                "a thread's major diameter must be greater than zero, got {major}"
            )));
        }
        answer["tapped_countersink"] = json!({
            "diameter": hole_sizes::tapped_countersink(major),
            "angle": COUNTERSINK_ANGLE_DEGREES,
        });
    }
    Ok(answer)
}
