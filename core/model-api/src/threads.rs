// SPDX-License-Identifier: MIT
//! The `thread_sizes` query: the size table of the panels (P9), and the
//! `thread_chamfer` query: a size's default end chamfer (mitcad#304), and
//! the `thread_profile` query: a custom thread's calculated profile
//! (mitcad#7288). The
//! `threads` query's list is the model's
//! ([`mitcad_model::Document::threads_json_of`],
//! `core/model/src/document/threads.rs`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::features::thread::{
    DEFAULT_CHAMFER_ANGLE, ThreadDiameters, check_diameters, default_chamfer_diameter,
};
use mitcad_model::features::thread::{UndercutForm, undercut};
use mitcad_model::features::thread_table::{self, ThreadBasis};
use mitcad_model::features::{ThreadData, ThreadStandard};

/// The `thread_sizes` query (P9, P11): the size table of the Hole and
/// Thread panels, every standard (or the one asked for), ISO metric first
/// and the default.
pub(super) fn thread_sizes_json(standard: Option<ThreadStandard>) -> Value {
    let mut standards: Vec<Value> = ThreadStandard::ALL
        .into_iter()
        .filter(|s| standard.is_none_or(|wanted| wanted == *s))
        .map(|s| {
            let sizes: Vec<Value> = thread_table::sizes(s)
                .into_iter()
                .map(|size| {
                    // A taper pipe thread's tap drill (mitcad#733); a
                    // straight one's bore is its minor diameter, so the
                    // Hole panel has no drill to fill in.
                    let drill = size
                        .designations
                        .last()
                        .and_then(|d| thread_table::lookup(s, d).ok())
                        .filter(|data| data.taper.is_some())
                        .map(|data| data.tap_drill());
                    let mut entry = json!({"size": size.size, "major_diameter": size.major,
                           "designations": size.designations});
                    if let Some(drill) = drill {
                        entry["tap_drill"] = json!(drill);
                    }
                    // No coarse pitch: the size alone names no thread
                    // (mitcad#7866).
                    if thread_table::needs_pitch(s, size.major) {
                        entry["pitch_required"] = json!(true);
                    }
                    // Where the designation names the side (`R 1/4` for a
                    // shaft, `Rc 1/4` for a hole, mitcad#6306); a standard
                    // of one side only is marked as a whole.
                    if !s.is_internal_only() {
                        let on = |internal: bool| -> Vec<&String> {
                            size.designations
                                .iter()
                                .filter(|d| {
                                    thread_table::named_side(s, d)
                                        .is_none_or(|side| side == internal)
                                })
                                .collect()
                        };
                        let (external, internal) = (on(false), on(true));
                        if external != internal {
                            entry["designations_external"] = json!(external);
                            entry["designations_internal"] = json!(internal);
                        }
                    }
                    entry
                })
                .collect();
            let (external, internal) = thread_table::classes(s);
            let mut entry = json!({
                "standard": s,
                "title": s.title(),
                "default": s == ThreadStandard::default(),
                "sizes": sizes,
                "classes_external": external,
                "classes_internal": internal,
                "default_class_external": s.default_class(false),
                "default_class_internal": s.default_class(true),
            });
            // For holes only (`Rp`, mitcad#6297).
            if s.is_internal_only() {
                entry["internal_only"] = json!(true);
            }
            entry
        })
        .collect();
    // A custom thread (mitcad#893) last: no sizes and no classes, its major
    // diameter and pitch given; the standards it may be based on, each
    // with its title and its classes, the first the default (mitcad#4503).
    if standard.is_none_or(|wanted| wanted == ThreadStandard::Custom) {
        let custom = ThreadStandard::Custom;
        let bases: Vec<Value> = ThreadBasis::ALL
            .into_iter()
            .map(|basis| {
                let s = basis.standard();
                let (external, internal) = thread_table::classes(s);
                json!({
                    "basis": basis,
                    "title": s.title(),
                    "classes_external": external,
                    "classes_internal": internal,
                    "designation_prefix": basis.designation_prefix(),
                })
            })
            .collect();
        standards.push(json!({
            "standard": custom,
            "title": custom.title(),
            "default": false,
            "custom": true,
            "sizes": [],
            "classes_external": [],
            "classes_internal": [],
            "default_class_external": custom.default_class(false),
            "default_class_internal": custom.default_class(true),
            "bases": bases,
        }));
    }
    json!({"standards": standards})
}

/// The `thread_chamfer` query (mitcad#304): a thread size's default end
/// chamfer, for the Thread panel's fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ThreadChamferQuery {
    #[serde(default)]
    standard: ThreadStandard,
    #[serde(default)]
    designation: String,
    #[serde(default)]
    internal: bool,
    /// A custom thread's basis (mitcad#4503; ISO metric without).
    #[serde(default)]
    basis: ThreadBasis,
    /// A custom thread's major diameter and pitch (mitcad#893).
    #[serde(default)]
    major: Option<f64>,
    #[serde(default)]
    pitch: Option<f64>,
    /// The diameters the thread gives its profile (mitcad#7288); the size's
    /// calculated ones without.
    #[serde(default)]
    diameters: Option<ThreadDiameters<f64>>,
}

pub(super) fn thread_chamfer_json(query: &ThreadChamferQuery) -> Result<Value, ApiError> {
    let own = query.diameters.as_ref();
    if let Some(d) = own {
        check_diameters(d.major, d.minor, d.pitch).map_err(ApiError)?;
    }
    let data = if query.standard == ThreadStandard::Custom {
        let (Some(major), Some(pitch)) = (query.major, query.pitch) else {
            return Err(ApiError(
                "a custom thread's chamfer needs its `major` diameter and `pitch`".to_owned(),
            ));
        };
        let size = if own.is_some() {
            ThreadData::custom_with_profile
        } else {
            ThreadData::custom_on
        };
        size(query.basis, major, pitch, "").map_err(ApiError)?
    } else {
        thread_table::lookup(query.standard, &query.designation).map_err(ApiError)?
    };
    let root = own.map(|d| if query.internal { d.major } else { d.minor });
    Ok(json!({
        "diameter": default_chamfer_diameter(&data, query.internal, root),
        "angle": DEFAULT_CHAMFER_ANGLE.to_degrees(),
    }))
}

/// The `thread_profile` query (mitcad#7288): the calculated diameters of a
/// custom thread's profile, for the Thread panel's fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ThreadProfileQuery {
    /// The standard it is based on (ISO metric without).
    #[serde(default)]
    basis: ThreadBasis,
    major: f64,
    pitch: f64,
    #[serde(default)]
    internal: bool,
}

/// The `thread_profile` query: `major_diameter`, `minor_diameter` and
/// `pitch_diameter` (mm) as a modelled thread is cut without diameters of
/// its own; the last two null where the pitch leaves that profile no core.
pub(super) fn thread_profile_json(query: &ThreadProfileQuery) -> Result<Value, ApiError> {
    let data = ThreadData::custom_with_profile(query.basis, query.major, query.pitch, "")
        .map_err(ApiError)?;
    let (major, minor, pitch) = data.profile(query.internal);
    let core = data.has_core();
    Ok(json!({
        "major_diameter": major,
        "minor_diameter": core.then_some(minor),
        "pitch_diameter": core.then_some(pitch),
    }))
}

/// The `thread_undercut` query (mitcad#3137): a size's undercut from the
/// public tables (`features::thread::undercut`), on a shaft or in a hole
/// (`internal`), of its `form`, for the Thread and Hole panels' fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ThreadUndercutQuery {
    #[serde(default)]
    standard: ThreadStandard,
    #[serde(default)]
    designation: String,
    #[serde(default)]
    internal: bool,
    #[serde(default)]
    form: UndercutForm,
    /// A custom thread's basis (mitcad#4503; ISO metric without).
    #[serde(default)]
    basis: ThreadBasis,
    /// A custom thread's major diameter and pitch (mitcad#893).
    #[serde(default)]
    major: Option<f64>,
    #[serde(default)]
    pitch: Option<f64>,
}

/// The `thread_undercut` query: the table row's `width`, `diameter`,
/// `radius` and `clear_width` (mm) and the transition's `angle` (degrees
/// to the axis); refused in words for a size the tables have no row for.
pub(super) fn thread_undercut_json(query: &ThreadUndercutQuery) -> Result<Value, ApiError> {
    let data = if query.standard == ThreadStandard::Custom {
        let (Some(major), Some(pitch)) = (query.major, query.pitch) else {
            return Err(ApiError(
                "a custom thread's undercut needs its `major` diameter and `pitch`".to_owned(),
            ));
        };
        ThreadData::custom_on(query.basis, major, pitch, "").map_err(ApiError)?
    } else {
        thread_table::lookup(query.standard, &query.designation).map_err(ApiError)?
    };
    if !matches!(
        query.standard,
        ThreadStandard::IsoMetric | ThreadStandard::Custom
    ) {
        return Err(ApiError(
            "the undercut tables are for metric threads".to_owned(),
        ));
    }
    let (Some(size), Some(row)) = (
        undercut::table_size(&data, query.internal, query.form),
        undercut::undercut_row(data.pitch, query.internal, query.form),
    ) else {
        return Err(ApiError(
            "the undercut tables have no row for this thread's pitch and form".to_owned(),
        ));
    };
    Ok(json!({
        "width": size.width,
        "diameter": size.diameter,
        "radius": size.radius,
        "clear_width": row.clear_width,
        "angle": size.angle.to_degrees(),
    }))
}

/// The `cam_thread_standard` query (mitcad#2782): a standard thread's
/// numbers for Turn Threading, outside or in a bore (`inside`), a taper's
/// X2 over `length` (its standard length when left out), the depth left out
/// at `pitch` (the standard's when left out) for a tool of `tool_angle`
/// (the form's when left out) and, a partial-profile insert, `tip_radius`.
/// Without `designation` (mitcad#3641), a thread typed without a standard:
/// only the depths at `pitch`, as the generation takes them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CamThreadStandardQuery {
    #[serde(default)]
    standard: ThreadStandard,
    #[serde(default)]
    designation: Option<String>,
    #[serde(default)]
    inside: bool,
    #[serde(default)]
    length: Option<f64>,
    #[serde(default)]
    pitch: Option<f64>,
    #[serde(default)]
    tool_angle: Option<f64>,
    #[serde(default)]
    tip_radius: Option<f64>,
}

/// The `cam_thread_standard` query: refused in words for a size the table
/// does not have, a multi-start thread or a thread of a size of its own;
/// a depth the generation would refuse (a partial-profile insert it has no
/// correction for, a tip radius below zero) is left out, with
/// `depth_problem` saying why, so that the size and the taper still answer.
pub(super) fn cam_thread_standard_json(query: &CamThreadStandardQuery) -> Result<Value, ApiError> {
    use mitcad_model_cam::cam::threading::{ThreadCut, auto_depth};
    if query.length.is_some_and(|l| !(l.is_finite() && l > 0.0)) {
        return Err(ApiError("A thread's length must be above zero.".to_owned()));
    }
    // The depth left out, as the generation works it out, or why it is not
    // known.
    let depth = |form, pitch, angle| {
        if query
            .tip_radius
            .is_some_and(|r| !(r.is_finite() && r >= 0.0))
        {
            return Err("The Insert Tip Radius must be zero or more.".to_owned());
        }
        auto_depth(form, pitch, query.inside, angle, query.tip_radius)
    };
    let Some(designation) = &query.designation else {
        // No standard (mitcad#3641): the pitch's depths for the insert.
        let pitch = query
            .pitch
            .filter(|p| p.is_finite() && *p > 0.0)
            .ok_or_else(|| ApiError("Give the thread's pitch.".to_owned()))?;
        let mut value = json!({
            "full_depth": auto_depth(None, pitch, query.inside, 60.0, None).map_err(ApiError)?,
        });
        match depth(None, pitch, query.tool_angle.unwrap_or(60.0)) {
            Ok(d) => value["depth"] = json!(d),
            Err(problem) => value["depth_problem"] = json!(problem),
        }
        return Ok(value);
    };
    let cut = ThreadCut::lookup(query.standard, designation, query.inside, query.length)
        .map_err(ApiError)?;
    let pitch = query
        .pitch
        .filter(|p| p.is_finite() && *p > 0.0)
        .unwrap_or(cut.pitch);
    let mut value = json!({
        "designation": cut.designation,
        "form": cut.form.id(),
        "angle": cut.form.angle(),
        "pitch": cut.pitch,
        "diameter": cut.diameter,
        "diameter_end": cut.diameter_end,
        "length": cut.length,
        "taper": cut.taper,
        "full_depth": cut.form.depth(pitch, query.inside),
    });
    match depth(
        Some(cut.form),
        pitch,
        query.tool_angle.unwrap_or(cut.form.angle()),
    ) {
        Ok(d) => value["depth"] = json!(d),
        Err(problem) => value["depth_problem"] = json!(problem),
    }
    Ok(value)
}
