// SPDX-License-Identifier: MIT
//! Ways of joining two profiles (mitcad#7472): the manifest's
//! `connections`, what `library check` says about them, and how they are
//! matched to where two profiles meet. The format is in
//! `docs/libraries.md`, "Connections"; the model reads the same entries as
//! `mitcad_model::build::ConnectionMeta`.
//!
//! A connector component (`build.connector`) is a connection as it is and
//! stays in `components`; an entry here is a set of parts and holes on a
//! profile's end.

use std::collections::BTreeSet;

use serde_json::Value;

use super::build::{Fit, JUNCTIONS, Kind, Resolved, SPACES, System, quantity};
use super::manifest::{Manifest, Problems, valid_id, valid_path};

/// How far a core bore may differ from the hole a thread needs, mm (as the
/// model's planner has it).
const BORE: f64 = 0.35;

const FIELDS: [&str; 19] = [
    "id",
    "name",
    "description",
    "preview",
    "systems",
    "only",
    "not",
    "junctions",
    "space",
    "part",
    "frame",
    "along",
    "bears_on",
    "screws",
    "machining",
    "supplier",
    "supplier_url",
    "mountable",
    "source",
];
const SCREW_FIELDS: [&str; 3] = ["screw", "seat", "under"];
const MACHINING_FIELDS: [&str; 5] = ["on", "frame", "turn", "from_seat", "hole"];
const HOLE_FIELDS: [&str; 7] = [
    "diameter",
    "depth",
    "thread",
    "kind",
    "from_end",
    "past_core",
    "through",
];
const MOUTH_FIELDS: [&str; 4] = ["type", "diameter", "depth", "angle"];
const CODE_FIELDS: [&str; 5] = ["code", "name", "holes", "mounted", "connection"];
const CODE_HOLE_FIELDS: [&str; 7] = [
    "at", "diameter", "thread", "kind", "through", "from_end", "axis",
];
const REFERENCE_FIELDS: [&str; 5] = ["library", "url", "rev", "component", "config"];

/// A field the format does not have is an error: a misspelled one would
/// leave a hole out without a word.
fn check_keys(value: &Value, known: &[&str], at: &str, out: &mut Problems) {
    match value.as_object() {
        Some(object) => {
            for key in object.keys() {
                if !known.contains(&key.as_str()) {
                    out.error(format!(
                        "{at}: {key} is no field of it ({})",
                        known.join(", ")
                    ));
                }
            }
        }
        None => out.error(format!("{at} is no object")),
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn entries<'a>(value: &'a Value, key: &str, at: &str, out: &mut Problems) -> &'a [Value] {
    match value.get(key) {
        None | Some(Value::Null) => &[],
        Some(Value::Array(list)) => list,
        Some(_) => {
            out.error(format!("{at}.{key} is no list"));
            &[]
        }
    }
}

/// A length above 0 (0 too with `zero`); None when it is missing or wrong,
/// which is said here.
fn length(value: &Value, key: &str, zero: bool, at: &str, out: &mut Problems) -> Option<f64> {
    let given = value.get(key).filter(|v| !v.is_null())?;
    match quantity(given, Kind::Length) {
        Ok(v) if v > 0.0 || (zero && v == 0.0) => Some(v),
        Ok(v) => {
            out.error(format!(
                "{at}.{key} is {v} mm; it must be {}",
                if zero { "0 or more" } else { "above 0" }
            ));
            None
        }
        Err(e) => {
            out.error(format!("{at}.{key}: {e}"));
            None
        }
    }
}

fn check_flag(value: &Value, key: &str, at: &str, out: &mut Problems) {
    if value
        .get(key)
        .is_some_and(|v| !v.is_null() && !v.is_boolean())
    {
        out.error(format!("{at}.{key} is neither true nor false"));
    }
}

fn check_reference(value: &Value, at: &str, out: &mut Problems) {
    check_keys(value, &REFERENCE_FIELDS, at, out);
    if !valid_id(text(value, "library")) || !valid_id(text(value, "component")) {
        out.error(format!(
            "{at} is no library reference ({{\"library\": id, \"component\": id, \"config\": row}})"
        ));
    }
}

/// Checks a hole's fields: those a connector's machining has too.
pub(super) fn check_hole(hole: &Value, at: &str, out: &mut Problems) {
    check_keys(hole, &HOLE_FIELDS, at, out);
    if length(hole, "diameter", false, at, out).is_none()
        && hole.get("diameter").is_none_or(Value::is_null)
    {
        out.error(format!("{at}.diameter is missing"));
    }
    length(hole, "depth", false, at, out);
    length(hole, "from_end", false, at, out);
    length(hole, "past_core", true, at, out);
    check_flag(hole, "through", at, out);
    if hole
        .get("thread")
        .is_some_and(|t| !t.is_null() && !t.is_string())
    {
        out.error(format!("{at}.thread is no designation"));
    }
    let Some(kind) = hole.get("kind").filter(|k| !k.is_null()) else {
        return;
    };
    let at = format!("{at}.kind");
    check_keys(kind, &MOUTH_FIELDS, &at, out);
    match text(kind, "type") {
        "simple" => {}
        "counterbore" | "countersink" => {
            if length(kind, "diameter", false, &at, out).is_none()
                && kind.get("diameter").is_none_or(Value::is_null)
            {
                out.error(format!("{at}.diameter is missing"));
            }
            length(kind, "depth", false, &at, out);
        }
        other => out.error(format!(
            "{at}.type {other} is none of simple, counterbore, countersink"
        )),
    }
}

fn check_machining(entry: &Value, has_part: bool, at: &str, out: &mut Problems) {
    check_keys(entry, &MACHINING_FIELDS, at, out);
    let (on, frame) = (text(entry, "on"), text(entry, "frame"));
    if !matches!(on, "a" | "b") {
        out.error(format!("{at}.on {on} is neither a nor b"));
    } else if !matches!((on, frame), ("a", "end" | "side") | ("b", "slot" | "far")) {
        out.error(format!(
            "{at}.frame {frame} is none of a profile's {}",
            if on == "a" {
                "whose end meets: end, side"
            } else {
                "whose side is met: slot, far"
            }
        ));
    }
    if !matches!(text(entry, "turn"), "" | "along" | "across") {
        out.error(format!(
            "{at}.turn {} is neither along nor across",
            text(entry, "turn")
        ));
    }
    length(entry, "from_seat", false, at, out);
    let Some(hole) = entry.get("hole").filter(|h| h.is_object()) else {
        out.error(format!("{at} has no hole"));
        return;
    };
    let hole_at = format!("{at}.hole");
    check_hole(hole, &hole_at, out);
    let given = |v: &Value, key: &str| v.get(key).is_some_and(|x| !x.is_null());
    if frame == "side" {
        if given(hole, "from_end") == given(entry, "from_seat") {
            out.error(format!(
                "{at}: a hole across the profile has either its distance from the end \
                 (hole.from_end) or from where the connector bears (from_seat)"
            ));
        }
        if given(entry, "from_seat") && !has_part {
            out.error(format!("{at}.from_seat: there is no part that bears"));
        }
    } else if given(hole, "from_end")
        || given(entry, "from_seat")
        || given(entry, "turn")
        || given(hole, "past_core")
    {
        out.error(format!(
            "{at}: only a hole across the profile (frame side) has a turn, a distance from the \
             end and a depth past the core"
        ));
    }
    if on == "a"
        && !given(hole, "depth")
        && !given(hole, "past_core")
        && hole.get("through") != Some(&Value::Bool(true))
    {
        out.error(format!("{hole_at} has neither a depth nor through"));
    }
}

/// What is wrong with the manifest's connections by themselves.
pub(super) fn check(manifest: &Manifest, out: &mut Problems) {
    let mut ids = BTreeSet::new();
    for (i, entry) in manifest.connections.iter().enumerate() {
        let id = text(entry, "id");
        let at = if id.is_empty() {
            format!("connections[{i}]")
        } else {
            format!("connection {id}")
        };
        check_keys(entry, &FIELDS, &at, out);
        if !valid_id(id) {
            out.error(format!(
                "{at}: {id} is no connection id (2 to 64 of a-z, 0-9 and -)"
            ));
        } else if !ids.insert(id) || manifest.component(id).is_some() {
            out.error(format!("{at}: the id {id} is used twice"));
        }
        if text(entry, "name").trim().is_empty() {
            out.error(format!("{at} has no name"));
        }
        let systems = entries(entry, "systems", &at, out);
        if systems.is_empty() {
            out.error(format!("{at} lists the slot systems it fits (systems)"));
        }
        for (k, system) in systems.iter().enumerate() {
            if let Err(e) = System::from_value(system) {
                out.error(format!("{at}.systems[{k}]: {e}"));
            }
        }
        for key in ["only", "not"] {
            for profile in entries(entry, key, &at, out) {
                let known = profile
                    .as_str()
                    .and_then(|p| manifest.component(p))
                    .is_some();
                if !known {
                    out.error(format!(
                        "{at}.{key}: {profile} is no component of the library"
                    ));
                }
            }
        }
        for junction in entries(entry, "junctions", &at, out) {
            if !junction.as_str().is_some_and(|j| JUNCTIONS.contains(&j)) {
                out.error(format!(
                    "{at}.junctions: {junction} is none of {}",
                    JUNCTIONS.join(", ")
                ));
            }
        }
        let space = text(entry, "space");
        if !space.is_empty() && !SPACES.contains(&space) {
            out.error(format!(
                "{at}.space {space} is none of {}",
                SPACES.join(", ")
            ));
        }
        let part = entry.get("part").filter(|p| !p.is_null());
        if let Some(part) = part {
            check_reference(part, &format!("{at}.part"), out);
            for key in ["frame", "along"] {
                if text(entry, key).is_empty() {
                    out.error(format!("{at}.{key} names a mount frame of its part"));
                }
            }
        }
        if !matches!(text(entry, "bears_on"), "" | "lip" | "end") {
            out.error(format!(
                "{at}.bears_on {} is neither lip nor end",
                text(entry, "bears_on")
            ));
        }
        let screws = entries(entry, "screws", &at, out);
        if part.is_none() && screws.is_empty() {
            out.error(format!("{at} has neither a part nor a screw"));
        }
        for (k, screw) in screws.iter().enumerate() {
            let at = format!("{at}.screws[{k}]");
            check_keys(screw, &SCREW_FIELDS, &at, out);
            match screw.get("screw").filter(|s| !s.is_null()) {
                Some(reference) => check_reference(reference, &format!("{at}.screw"), out),
                None => out.error(format!("{at} names no screw")),
            }
            if !matches!(text(screw, "seat"), "lip" | "far") {
                out.error(format!(
                    "{at}.seat {} is neither lip nor far",
                    text(screw, "seat")
                ));
            }
            length(screw, "under", true, &at, out);
        }
        for (k, machining) in entries(entry, "machining", &at, out).iter().enumerate() {
            check_machining(
                machining,
                part.is_some(),
                &format!("{at}.machining[{k}]"),
                out,
            );
        }
        check_flag(entry, "mountable", &at, out);
        if text(entry, "source").trim().is_empty() {
            out.error(format!(
                "{at} does not say where its sizes come from (source)"
            ));
        }
        let preview = text(entry, "preview");
        if preview.is_empty() {
            out.warn(format!("{at}: no preview image"));
        } else if !valid_path(preview) || !preview.ends_with(".png") {
            out.error(format!("{at}: {preview} is no path of a PNG image"));
        }
        if !fits_one(manifest, entry) {
            out.warn(format!("{at} fits no profile of the library"));
        }
    }
}

/// Whether a profile of the library takes the connection on both sides.
fn fits_one(manifest: &Manifest, entry: &Value) -> bool {
    manifest.components.iter().any(|c| {
        let Some(build) = c
            .build
            .as_ref()
            .filter(|b| text(b, "role") == "profile" && b.get("system").is_some())
        else {
            return false;
        };
        let side = serde_json::json!({"part": c.id, "bores": bores(build)});
        let junction = serde_json::json!({
            "systems": [build["system"], build["system"]], "a": side, "b": side,
        });
        matches!(fit(entry, &junction), Fit::Fits(_))
    })
}

fn bores(build: &Value) -> Vec<Value> {
    build
        .get("frames")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|f| text(f, "kind") == "bore")
        .map(|f| {
            f.get("diameter")
                .and_then(|d| quantity(d, Kind::Length).ok())
                .map_or(Value::Null, |d| serde_json::json!(d))
        })
        .collect()
}

/// Checks that the parts and screws the connections name are there.
pub(super) fn check_references(
    manifest: &Manifest,
    resolve: &mut dyn FnMut(&str, &str) -> Resolved,
    out: &mut Problems,
) {
    for entry in &manifest.connections {
        let mut named: Vec<(String, &Value)> = Vec::new();
        if let Some(part) = entry.get("part").filter(|p| p.is_object()) {
            named.push(("part".to_owned(), part));
        }
        let screws = entry.get("screws").and_then(Value::as_array);
        for (k, screw) in screws.into_iter().flatten().enumerate() {
            if let Some(reference) = screw.get("screw").filter(|s| s.is_object()) {
                named.push((format!("screws[{k}].screw"), reference));
            }
        }
        for (path, reference) in named {
            let at = format!("connection {}.{path}", text(entry, "id"));
            let (library, id) = (text(reference, "library"), text(reference, "component"));
            if library.is_empty() || id.is_empty() {
                continue;
            }
            let config = reference.get("config").and_then(Value::as_str);
            match resolve(library, id) {
                Resolved::Found(rows) => {
                    if let Some(config) = config
                        && !rows.iter().any(|r| r == config)
                    {
                        out.error(format!(
                            "{at}: {library}/{id} has no configuration {config}"
                        ));
                    }
                }
                Resolved::Missing => {
                    out.error(format!("{at}: {library} has no component {id}"));
                }
                Resolved::Unknown => out.warn(format!(
                    "{at}: the library {library} is not fetched here, so {id} was not checked"
                )),
            }
        }
    }
}

/// Checks a profile's `machining_codes` (`docs/libraries.md`, "Machining
/// codes").
pub(super) fn check_codes(build: &Value, label: &str, out: &mut Problems) {
    let at = format!("{label}: build");
    let mut seen = BTreeSet::new();
    for (i, code) in entries(build, "machining_codes", &at, out)
        .iter()
        .enumerate()
    {
        let at = format!("{at}.machining_codes[{i}]");
        check_keys(code, &CODE_FIELDS, &at, out);
        let name = text(code, "code");
        if name.trim().is_empty() {
            out.error(format!("{at} has no code"));
        } else if !seen.insert(name) {
            out.error(format!("{at}: the code {name} is listed twice"));
        }
        check_flag(code, "mounted", &at, out);
        let holes = entries(code, "holes", &at, out);
        if holes.is_empty() {
            out.error(format!("{at} says what it makes (holes)"));
        }
        for (k, hole) in holes.iter().enumerate() {
            let at = format!("{at}.holes[{k}]");
            check_keys(hole, &CODE_HOLE_FIELDS, &at, out);
            length(hole, "diameter", false, &at, out);
            length(hole, "from_end", false, &at, out);
            check_flag(hole, "through", &at, out);
            match text(hole, "at") {
                "end" => {}
                "side" => {
                    if hole.get("from_end").is_none_or(Value::is_null) {
                        out.error(format!("{at}.from_end is missing"));
                    }
                }
                other => out.error(format!("{at}.at {other} is neither end nor side")),
            }
            if !matches!(text(hole, "axis"), "" | "x" | "y") {
                out.error(format!("{at}.axis is neither x nor y"));
            }
            if !matches!(
                text(hole, "kind"),
                "" | "simple" | "counterbore" | "countersink"
            ) {
                out.error(format!(
                    "{at}.kind is none of simple, counterbore, countersink"
                ));
            }
        }
    }
}

/// How a connection fits where two profiles meet (`build_junctions`' entry
/// or `build_preview`'s `meets`): the systems of both, the profiles
/// themselves, the kind of junction and the core bores of the one whose
/// end meets.
pub fn fit(entry: &Value, junction: &Value) -> Fit {
    if junction.get("wood").is_some_and(Value::is_object) {
        return Fit::No;
    }
    let list = |key: &str| {
        entry
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    };
    let mut reasons = Vec::new();
    let kind = text(junction, "kind");
    let kinds: Vec<&str> = list("junctions").filter_map(Value::as_str).collect();
    if !kind.is_empty() && !kinds.is_empty() && !kinds.contains(&kind) {
        reasons.push(format!(
            "it goes on {} junctions, not on {kind}",
            kinds.join(", ")
        ));
    }
    let made_for: Vec<System> = list("systems")
        .filter_map(|s| System::from_value(s).ok())
        .collect();
    let mut unfitted: Vec<String> = Vec::new();
    for system in junction
        .get("systems")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match System::from_value(system) {
            Ok(system) if made_for.iter().any(|m| m.fits(&system)) => {}
            Ok(system) => {
                if !unfitted.contains(&system.text()) {
                    unfitted.push(system.text());
                }
            }
            Err(_) => return Fit::No,
        }
    }
    if !unfitted.is_empty() {
        reasons.push(format!(
            "it is made for {}, not {}",
            made_for
                .iter()
                .map(System::text)
                .collect::<Vec<_>>()
                .join(" or "),
            unfitted.join(" and ")
        ));
    }
    let only: Vec<&str> = list("only").filter_map(Value::as_str).collect();
    let not: Vec<&str> = list("not").filter_map(Value::as_str).collect();
    let refused = ["a", "b"].iter().any(|side| {
        junction
            .get(*side)
            .and_then(|s| s.get("part"))
            .and_then(Value::as_str)
            .is_some_and(|p| not.contains(&p) || (!only.is_empty() && !only.contains(&p)))
    });
    if refused && unfitted.is_empty() {
        reasons.push("it does not go on this profile".to_owned());
    }
    // A core bore holds it, of its thread's size when it has one.
    let threaded = list("machining").find_map(|m| {
        let hole = m.get("hole")?;
        (text(m, "on") == "a" && text(m, "frame") == "end" && !text(hole, "thread").is_empty())
            .then(|| quantity(hole.get("diameter")?, Kind::Length).ok())
            .flatten()
    });
    if unfitted.is_empty()
        && let Some(bores) = junction
            .get("a")
            .and_then(|a| a.get("bores"))
            .and_then(Value::as_array)
    {
        if bores.is_empty() {
            reasons.push("the profile whose end meets has no core bore".to_owned());
        } else if let Some(wanted) = threaded
            && !bores
                .iter()
                .any(|b| b.as_f64().is_none_or(|b| (b - wanted).abs() <= BORE))
        {
            reasons.push("the profile's core bore is not the size its thread needs".to_owned());
        }
    }
    match reasons.len() {
        0 => Fit::Fits(2),
        1 => Fit::Near(reasons.remove(0)),
        _ => Fit::No,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn direct() -> Value {
        json!({
            "id": "direct", "name": "Direct connection", "systems": ["B/6"],
            "junctions": ["L", "T"], "source": "a data sheet",
            "screws": [{"screw": {"library": "lib", "component": "screw"}, "seat": "lip"}],
            "machining": [
                {"on": "a", "frame": "end",
                 "hole": {"diameter": 5, "depth": 15, "thread": "M6"}},
                {"on": "b", "frame": "slot", "hole": {"diameter": 5.5, "through": true}},
            ],
        })
    }

    fn problems(entry: Value) -> Vec<String> {
        let manifest = Manifest {
            id: "lib".to_owned(),
            connections: vec![entry],
            ..Manifest::default()
        };
        let mut out = Problems::default();
        check(&manifest, &mut out);
        out.errors
    }

    #[test]
    fn a_misspelled_field_and_a_missing_source_are_errors() {
        assert!(problems(direct()).is_empty());
        let mut entry = direct();
        entry["machining"][1]["hole"]["trough"] = json!(true);
        entry["source"] = json!("");
        let found = problems(entry);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].contains("trough is no field"), "{found:?}");
        assert!(found[1].contains("where its sizes come from"), "{found:?}");
    }

    #[test]
    fn a_profile_that_cannot_take_it_is_a_near_fit_with_its_reason() {
        let at = |system: &str, bores: Value| {
            json!({"kind": "T", "systems": [system, "B6/20"],
                   "a": {"part": "p", "bores": bores}, "b": {"part": "p", "bores": bores}})
        };
        assert!(matches!(
            fit(&direct(), &at("B6/20", json!([5.0]))),
            Fit::Fits(_)
        ));
        for (junction, word) in [
            (at("I5/20", json!([4.2])), "made for"),
            (at("B6/20", json!([])), "no core bore"),
            (at("B6/20", json!([6.8])), "not the size"),
        ] {
            match fit(&direct(), &junction) {
                Fit::Near(reason) => assert!(reason.contains(word), "{reason}"),
                other => panic!("{other:?}"),
            }
        }
    }
}
