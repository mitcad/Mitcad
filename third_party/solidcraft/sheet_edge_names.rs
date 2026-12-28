// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 SolidCraft contributors
//
// Adapted from SolidCraft (https://github.com/tangency-labs/solidcraft, release
// v0.73.0, commit 7d8c105da5adc2a2b3b9598502f328e43cd2563a):
// `crates/doc/src/format/v78/sheet-edge-names-per-component.rs`.
// Changes: the step returns `Result<(), String>`, lengths are the standard
// library's, the two limits are constants of this file, and one comparison is
// written without its negation.

//! Format 78: a flange's or a hem's edges saved by the sheet's own names take
//! the model's names also where several components hold a sheet of the same
//! name.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use serde_json::Value;

/// The most features a design holds.
const MAX_FEATURES: usize = 10_000;
/// The most curves a sketch holds.
const CEILING_CURVES: usize = 200_000;

/// The features that make a sheet.
const MAKERS: [&str; 5] = [
    "sheet_base",
    "sheet_contour",
    "sheet_convert",
    "sheet_recognize",
    "sheet_surface_convert",
];

/// The features that make a sheet of a body they convert.
const CONVERSIONS: [&str; 3] = ["sheet_convert", "sheet_recognize", "sheet_surface_convert"];

/// How deep a flange stands on flanges before it, at most, whose names are followed.
const DEPTH: usize = 64;

/// Maximum total `body_names` entries inspected across all features.
const MAX_BODY_NAMES: usize = 200_000;
/// Maximum total `edge_names` entries inspected across all sheet flanges and hems.
const MAX_EDGE_NAMES: usize = 200_000;
/// Maximum total pairwise collinearity checks performed in one upgrade step.
const MAX_LINE_CHECKS: usize = 2_000_000;
/// Lines at least this long (mm) have angular collinearity window `2e-6 / L <= 2e-4` rad.
const LONG_LINE: f64 = 1e-2;
/// Period of the piecewise-linear half-circle angle parameter (`2 * sqrt(2)`).
const ANGLE_PERIOD: f64 = 2.0 * std::f64::consts::SQRT_2;
/// Angular search window covering `2e-4` rad with generous floating-point safety margin.
const ANGLE_MARGIN: f64 = 3e-4;
/// In-plane distance tolerance (mm) for verifying a saved flange pick point against a base edge.
const PICK_IN_PLANE_TOL: f64 = 1.0;
/// Out-of-plane tolerance (mm) added around `[0, thickness]` for a saved base edge pick.
const PICK_HEIGHT_TOL: f64 = 1.0;
/// Default steel sheet thickness (mm) when no rule specifies a numeric thickness.
const DEFAULT_THICKNESS_MM: f64 = 2.5;
/// Maximum thickness bound (mm) when a rule's thickness is a non-literal expression.
const UNKNOWN_THICKNESS_BOUND_MM: f64 = 50.0;

fn kind(f: &Value) -> Option<&str> {
    f.get("type").and_then(Value::as_str)
}

fn id(f: &Value) -> Option<u64> {
    f.get("id").and_then(Value::as_u64)
}

fn component_of(f: &Value) -> u64 {
    f.get("component").and_then(Value::as_u64).unwrap_or(0)
}

/// Whether feature `f` may copy a body, and a sheet body's sheet with it: a pattern, a mirror, or
/// a move that copies.
fn copies(f: &Value) -> bool {
    matches!(kind(f), Some("pattern" | "mirror"))
        || (kind(f) == Some("move") && f.get("copy").and_then(Value::as_bool) == Some(true))
}

/// Whether an edge name is in the legacy sheet-local form (`base:...` or `F<f>.<k>:...`) rather
/// than an already-migrated model name (`<face A>|<face B>`).
fn is_legacy_edge_name(name: &str) -> bool {
    if name.contains('|') {
        return false;
    }
    let Some((edge, side)) = name.rsplit_once(':') else {
        return false;
    };
    if !matches!(side, "top" | "bottom") {
        return false;
    }
    if edge.starts_with("base:") {
        return true;
    }
    edge.split_once(':')
        .is_some_and(|(tag, _)| tag.starts_with('F') && tag.contains('.'))
}

fn is_legacy_chain_name(name: &str) -> bool {
    is_legacy_edge_name(name) && !name.starts_with("base:")
}

/// If `name` is already a model edge name for a sheet edge (`<face A>|<face B>`, where one face is
/// a sheet rim and the other is the matching cap on the same feature), return the rim face name.
fn migrated_rim(name: &str) -> Option<&str> {
    let (a, b) = name.split_once('|')?;
    if b.contains('|') {
        return None;
    }
    fn parse(face: &str) -> Option<(&str, &str, Option<&str>)> {
        let rest = face.strip_prefix('F')?;
        let (fid, after_id) = rest.split_once(':')?;
        if fid.is_empty() || !fid.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        match after_id.split_once(':') {
            Some((role, on)) if !on.is_empty() => Some((fid, role, Some(on))),
            None => Some((fid, after_id, None)),
            _ => None,
        }
    }
    let (fa, ra, oa) = parse(a)?;
    let (fb, rb, ob) = parse(b)?;
    if fa != fb {
        return None;
    }
    let matches_pair =
        |rim_role: &str, rim_on: Option<&str>, cap_role: &str, cap_on: Option<&str>| -> bool {
            if !matches!(cap_role, "top" | "bottom") {
                return false;
            }
            match (rim_role, rim_on, cap_on) {
                ("side", Some(_), None) => true,
                ("far" | "end0" | "end1", Some(r_on), Some(c_on)) => r_on == c_on,
                _ => false,
            }
        };
    if matches_pair(ra, oa, rb, ob) {
        Some(a)
    } else if matches_pair(rb, ob, ra, oa) {
        Some(b)
    } else {
        None
    }
}

/// The base flange feature id at the root of a migrated sheet rim face (`F4:side:l1` or
/// `F5:far:F4:side:l1` -> `Some(4)`).
fn rim_base_id(mut rim: &str) -> Option<u64> {
    for _ in 0..=DEPTH {
        let rest = rim.strip_prefix('F')?;
        let (fid, after) = rest.split_once(':')?;
        if fid.is_empty() || !fid.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let (role, tail) = after.split_once(':')?;
        if role == "side" {
            return (!tail.is_empty())
                .then(|| fid.parse::<u64>().ok())
                .flatten();
        }
        if matches!(role, "far" | "end0" | "end1") {
            rim = tail;
            continue;
        }
        return None;
    }
    None
}

/// Extract the saved 3D pick point from the `k`th entry of a `sheet_flange` or `sheet_hem`'s
/// `edges` array (`[x, y, z]` or `{"point": [x, y, z], ...}`).
fn edge_pick_point(feature: &Value, k: usize) -> Option<[f64; 3]> {
    let entry = feature.get("edges")?.as_array()?.get(k)?;
    let coords = entry
        .as_array()
        .or_else(|| entry.get("point").and_then(Value::as_array))?;
    let p = [
        coords.first()?.as_f64()?,
        coords.get(1)?.as_f64()?,
        coords.get(2)?.as_f64()?,
    ];
    p.iter().all(|c| c.is_finite()).then_some(p)
}

#[derive(Clone, Copy)]
struct Frame {
    origin: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    n: [f64; 3],
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(a: [f64; 3]) -> Option<[f64; 3]> {
    let len = dot3(a, a).sqrt();
    if !(len > 1e-12 && len.is_finite()) {
        return None;
    }
    Some([a[0] / len, a[1] / len, a[2] / len])
}

fn vec3_json(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    let p = [
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ];
    p.iter().all(|c| c.is_finite()).then_some(p)
}

fn frame_from_axes(origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> Option<Frame> {
    if !origin.iter().all(|c| c.is_finite()) {
        return None;
    }
    let x = norm3(x)?;
    let n = norm3(cross3(x, y))?;
    let y = norm3(cross3(n, x))?;
    Some(Frame { origin, x, y, n })
}

fn parse_plane_json(
    plane: &Value,
    features: &[Value],
    first_by_id: &HashMap<u64, usize>,
    expected_comp: u64,
    depth: usize,
) -> Option<Frame> {
    if depth > 8 {
        return None;
    }
    match plane.get("type").and_then(Value::as_str)? {
        "origin" => {
            let name = plane.get("name").and_then(Value::as_str)?;
            match name.to_ascii_uppercase().as_str() {
                "XY" | "TOP" => frame_from_axes([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                "XZ" | "FRONT" => {
                    frame_from_axes([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0])
                }
                "YZ" | "RIGHT" => {
                    frame_from_axes([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0])
                }
                _ => None,
            }
        }
        "custom" | "face" => {
            let p = plane.get("plane")?;
            frame_from_axes(
                vec3_json(p.get("origin")?)?,
                vec3_json(p.get("x")?)?,
                vec3_json(p.get("y")?)?,
            )
        }
        "flipped" => {
            let mut f = parse_plane_json(
                plane.get("base")?,
                features,
                first_by_id,
                expected_comp,
                depth + 1,
            )?;
            if plane.get("about_y").and_then(Value::as_bool) == Some(true) {
                f.x = [-f.x[0], -f.x[1], -f.x[2]];
            } else {
                f.y = [-f.y[0], -f.y[1], -f.y[2]];
            }
            f.n = [-f.n[0], -f.n[1], -f.n[2]];
            Some(f)
        }
        "construction" => {
            if plane.get("placement").is_some_and(|v| !v.is_null()) {
                return None;
            }
            let fid = plane.get("feature").and_then(Value::as_u64)?;
            let idx = *first_by_id.get(&fid)?;
            let target = features.get(idx)?;
            if kind(target) != Some("construction_plane") || component_of(target) != expected_comp {
                return None;
            }
            parse_plane_json(
                target.get("plane")?,
                features,
                first_by_id,
                expected_comp,
                depth + 1,
            )
        }
        _ => None,
    }
}

/// Parse a literal thickness expression in millimetres, or `None` for parametric formulas.
fn parse_mm(v: &Value) -> Option<f64> {
    if let Some(n) = v.as_f64() {
        return (n.is_finite() && n > 0.0).then_some(n);
    }
    let s = v.as_str()?.trim();
    let (num, scale) = if let Some(n) = s.strip_suffix("mm") {
        (n, 1.0)
    } else if let Some(n) = s.strip_suffix("cm") {
        (n, 10.0)
    } else if let Some(n) = s.strip_suffix("in") {
        (n, 25.4)
    } else if let Some(n) = s.strip_suffix('m') {
        (n, 1000.0)
    } else {
        (s, 1.0)
    };
    let val: f64 = num.trim().parse().ok()?;
    let mm = val * scale;
    (mm.is_finite() && mm > 0.0).then_some(mm)
}

/// Upper bound on the sheet thickness (mm) for base flange `base`, read from `v["sheet"]`.
fn base_thickness_bound(doc: &Value, base: &Value) -> f64 {
    let sheet = doc.get("sheet");
    let rule_name = base
        .get("rule")
        .and_then(Value::as_str)
        .or_else(|| sheet.and_then(|s| s.get("active")).and_then(Value::as_str));
    let rules = sheet.and_then(|s| s.get("rules")).and_then(Value::as_array);
    let rule = rules.and_then(|list| match rule_name {
        Some(name) => list
            .iter()
            .find(|r| r.get("name").and_then(Value::as_str) == Some(name)),
        None => list.first(),
    });
    match rule.and_then(|r| r.get("thickness")) {
        Some(expr) => parse_mm(expr).unwrap_or(UNKNOWN_THICKNESS_BOUND_MM),
        None => DEFAULT_THICKNESS_MM,
    }
}

/// Whether `assembly.occurrences` has a non-identity placement for `comp`.
fn component_has_non_identity_placement(doc: &Value, comp: u64) -> bool {
    let Some(occurrences) = doc
        .get("assembly")
        .and_then(|a| a.get("occurrences"))
        .and_then(Value::as_array)
    else {
        return false;
    };
    for occ in occurrences {
        if occ.get("component").and_then(Value::as_u64) != Some(comp) {
            continue;
        }
        let Some(t) = occ.get("transform").and_then(Value::as_array) else {
            continue;
        };
        if t.len() == 16 {
            let ident = [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ];
            for (got, want) in t.iter().zip(ident) {
                if got.as_f64().is_none_or(|x| (x - want).abs() > 1e-9) {
                    return true;
                }
            }
        } else if t.len() == 4 {
            for (r, row) in t.iter().enumerate() {
                let Some(cols) = row.as_array() else {
                    return true;
                };
                if cols.len() != 4 {
                    return true;
                }
                for (c, val) in cols.iter().enumerate() {
                    let want = if r == c { 1.0 } else { 0.0 };
                    if val.as_f64().is_none_or(|x| (x - want).abs() > 1e-9) {
                        return true;
                    }
                }
            }
        } else if !t.is_empty() {
            return true;
        }
    }
    false
}

/// Distance from 2D point `p` to line segment `a..b`.
fn dist_to_segment_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq > 1e-18 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PickMatch {
    Matches,
    NoMatch,
    Unknown,
}

enum Keeper {
    One(usize),
    Many,
}

#[derive(Default)]
struct ComponentTrack {
    maker_count: usize,
    first_maker: Option<usize>,
    tainted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BaseSource {
    ExplicitBody,
    GlobalSole,
    ComponentSole,
}

/// Precomputed `O(1)` lookups over the design's feature list, tracking both v62's global scope and
/// per-component sheet ownership.
struct FeatureIndex<'a> {
    doc: &'a Value,
    features: &'a [Value],
    /// Global `body -> sheet_base` (matches v62).
    global_body_base: HashMap<&'a str, usize>,
    /// Per-component `(component, body) -> sheet_base`.
    comp_body_base: HashMap<(u64, &'a str), usize>,
    /// Global sole `sheet_base` before each feature (matches v62).
    global_sole_before: Vec<Option<usize>>,
    /// Per-component sole `sheet_base` before each feature.
    comp_sole_before: Vec<Option<usize>>,
    /// First feature index of a `move` affecting each component.
    first_move_in_comp: HashMap<u64, usize>,
    /// First feature index of a `move` whose target component could not be determined.
    first_global_move: Option<usize>,
    /// All `sheet_base` feature indices in feature order.
    sheet_bases: Vec<usize>,
    /// First feature index for each feature id.
    first_by_id: HashMap<u64, usize>,
    /// First sketch feature index for each sketch id.
    sketches: HashMap<u64, usize>,
}

impl<'a> FeatureIndex<'a> {
    fn build(doc: &'a Value, features: &'a [Value]) -> Result<Self, String> {
        let mut global_keepers: HashMap<&'a str, Keeper> = HashMap::new();
        let mut comp_keepers: HashMap<(u64, &'a str), Keeper> = HashMap::new();
        let mut global_converted: HashSet<&'a str> = HashSet::new();
        let mut comp_converted: HashSet<(u64, &'a str)> = HashSet::new();
        let mut body_owner_comp: HashMap<&'a str, Option<u64>> = HashMap::new();
        let mut first_by_id = HashMap::with_capacity(features.len());
        let mut sketches = HashMap::new();
        let mut sheet_bases = Vec::new();
        let mut total_body_names = 0usize;

        for (idx, f) in features.iter().enumerate() {
            let comp = component_of(f);
            if let Some(fid) = id(f) {
                first_by_id.entry(fid).or_insert(idx);
                if kind(f) == Some("sketch") {
                    sketches.entry(fid).or_insert(idx);
                }
            }
            if kind(f) == Some("sheet_base") {
                sheet_bases.push(idx);
            }
            if let Some(names) = f.get("body_names").and_then(Value::as_array) {
                total_body_names = total_body_names.saturating_add(names.len());
                if total_body_names > MAX_BODY_NAMES {
                    return Err("too many body names in design".to_owned());
                }
                for name in names.iter().filter_map(Value::as_str) {
                    match global_keepers.entry(name) {
                        Entry::Vacant(entry) => {
                            entry.insert(Keeper::One(idx));
                        }
                        Entry::Occupied(mut entry) => {
                            if !matches!(entry.get(), Keeper::One(prev) if *prev == idx) {
                                entry.insert(Keeper::Many);
                            }
                        }
                    }
                    match comp_keepers.entry((comp, name)) {
                        Entry::Vacant(entry) => {
                            entry.insert(Keeper::One(idx));
                        }
                        Entry::Occupied(mut entry) => {
                            if !matches!(entry.get(), Keeper::One(prev) if *prev == idx) {
                                entry.insert(Keeper::Many);
                            }
                        }
                    }
                    match body_owner_comp.entry(name) {
                        Entry::Vacant(entry) => {
                            entry.insert(Some(comp));
                        }
                        Entry::Occupied(mut entry) => {
                            if *entry.get() != Some(comp) {
                                entry.insert(None);
                            }
                        }
                    }
                }
            }
            if kind(f).is_some_and(|k| CONVERSIONS.contains(&k))
                && let Some(body) = f.get("body").and_then(Value::as_str)
            {
                global_converted.insert(body);
                comp_converted.insert((comp, body));
            }
        }

        let mut global_sole_before = Vec::with_capacity(features.len());
        let mut comp_sole_before = Vec::with_capacity(features.len());
        let mut first_move_in_comp: HashMap<u64, usize> = HashMap::new();
        let mut first_global_move: Option<usize> = None;
        let mut global_maker_count = 0usize;
        let mut global_first_maker: Option<usize> = None;
        let mut global_had_copy = false;
        let mut comp_tracks: HashMap<u64, ComponentTrack> = HashMap::new();
        let mut all_comps_tainted = false;

        for (idx, f) in features.iter().enumerate() {
            let comp = component_of(f);
            let global_sole = if global_maker_count == 1 && !global_had_copy {
                global_first_maker.filter(|&m| features.get(m).and_then(kind) == Some("sheet_base"))
            } else {
                None
            };
            global_sole_before.push(global_sole);

            let comp_sole = if all_comps_tainted {
                None
            } else {
                comp_tracks
                    .get(&comp)
                    .filter(|t| t.maker_count == 1 && !t.tainted)
                    .and_then(|t| t.first_maker)
                    .filter(|&m| features.get(m).and_then(kind) == Some("sheet_base"))
            };
            comp_sole_before.push(comp_sole);

            if kind(f).is_some_and(|k| MAKERS.contains(&k)) {
                global_maker_count += 1;
                if global_first_maker.is_none() {
                    global_first_maker = Some(idx);
                }
                let track = comp_tracks.entry(comp).or_default();
                track.maker_count += 1;
                if track.first_maker.is_none() {
                    track.first_maker = Some(idx);
                }
            }
            if kind(f) == Some("body_transfer") {
                match (
                    f.get("from").and_then(Value::as_u64),
                    f.get("to").and_then(Value::as_u64),
                ) {
                    (Some(from), Some(to)) => {
                        comp_tracks.entry(from).or_default().tainted = true;
                        comp_tracks.entry(to).or_default().tainted = true;
                    }
                    _ => all_comps_tainted = true,
                }
            }
            if kind(f) == Some("move") {
                first_move_in_comp.entry(comp).or_insert(idx);
                let bodies = f
                    .get("bodies")
                    .and_then(Value::as_array)
                    .map_or(&[][..], Vec::as_slice);
                if bodies.is_empty() {
                    first_global_move.get_or_insert(idx);
                } else {
                    for body in bodies {
                        match body
                            .as_str()
                            .and_then(|name| body_owner_comp.get(name).copied().flatten())
                        {
                            Some(owner) => {
                                first_move_in_comp.entry(owner).or_insert(idx);
                            }
                            None => {
                                first_global_move.get_or_insert(idx);
                            }
                        }
                    }
                }
            }
            if copies(f) {
                global_had_copy = true;
                comp_tracks.entry(comp).or_default().tainted = true;
                let bodies = f
                    .get("bodies")
                    .and_then(Value::as_array)
                    .map_or(&[][..], Vec::as_slice);
                let ref_features = f
                    .get("features")
                    .and_then(Value::as_array)
                    .map_or(&[][..], Vec::as_slice);
                if bodies.is_empty() && ref_features.is_empty() {
                    all_comps_tainted = true;
                } else {
                    for body in bodies {
                        match body
                            .as_str()
                            .and_then(|name| body_owner_comp.get(name).copied().flatten())
                        {
                            Some(owner) => comp_tracks.entry(owner).or_default().tainted = true,
                            None => all_comps_tainted = true,
                        }
                    }
                    for fid in ref_features {
                        match fid
                            .as_u64()
                            .and_then(|fid| first_by_id.get(&fid))
                            .and_then(|&i| features.get(i))
                        {
                            Some(target) => {
                                comp_tracks.entry(component_of(target)).or_default().tainted = true
                            }
                            None => all_comps_tainted = true,
                        }
                    }
                }
            }
        }

        let mut global_body_base = HashMap::new();
        for (name, keeper) in global_keepers {
            if !name.is_empty()
                && !global_converted.contains(name)
                && let Keeper::One(idx) = keeper
                && features.get(idx).and_then(kind) == Some("sheet_base")
            {
                global_body_base.insert(name, idx);
            }
        }
        let mut comp_body_base = HashMap::new();
        for ((comp, name), keeper) in comp_keepers {
            if !name.is_empty()
                && !comp_converted.contains(&(comp, name))
                && let Keeper::One(idx) = keeper
                && features.get(idx).and_then(kind) == Some("sheet_base")
            {
                comp_body_base.insert((comp, name), idx);
            }
        }

        Ok(Self {
            doc,
            features,
            global_body_base,
            comp_body_base,
            global_sole_before,
            comp_sole_before,
            first_move_in_comp,
            first_global_move,
            sheet_bases,
            first_by_id,
            sketches,
        })
    }

    /// Whether `v62/sheet-edge-names.rs` already resolved feature `at` through its global rules.
    fn covered_by_v62(&self, at: usize) -> bool {
        let Some(f) = self.features.get(at) else {
            return false;
        };
        if let Some(body) = f
            .get("body")
            .and_then(Value::as_str)
            .filter(|b| !b.is_empty())
            && self.global_body_base.contains_key(body)
        {
            return true;
        }
        self.global_sole_before.get(at).copied().flatten().is_some()
    }

    /// Whether base flange `base_idx` is compatible with an explicit `body` pick on a flange:
    /// either the flange names no body, the base saved no `body_names`, or `body` is among them.
    fn base_matches_body(&self, base_idx: usize, body: Option<&str>) -> bool {
        let Some(body) = body else { return true };
        let Some(names) = self
            .features
            .get(base_idx)
            .and_then(|f| f.get("body_names"))
            .and_then(Value::as_array)
        else {
            return true;
        };
        if names.is_empty() {
            return true;
        }
        names.iter().any(|n| n.as_str() == Some(body))
    }

    /// The base flange for feature `at`, together with how ownership was established.
    fn base_of(&self, at: usize) -> Option<(usize, BaseSource)> {
        let f = self.features.get(at)?;
        let comp = component_of(f);
        let body = f
            .get("body")
            .and_then(Value::as_str)
            .filter(|b| !b.is_empty());
        if let Some(body) = body {
            if let Some(&idx) = self.global_body_base.get(body) {
                return Some((idx, BaseSource::ExplicitBody));
            }
            if let Some(&idx) = self.comp_body_base.get(&(comp, body)) {
                return Some((idx, BaseSource::ExplicitBody));
            }
        }
        if let Some(idx) = self.global_sole_before.get(at).copied().flatten()
            && self.base_matches_body(idx, body)
        {
            return Some((idx, BaseSource::GlobalSole));
        }
        if let Some(idx) = self.comp_sole_before.get(at).copied().flatten()
            && self.base_matches_body(idx, body)
        {
            return Some((idx, BaseSource::ComponentSole));
        }
        None
    }

    fn comp_moved_before(&self, comp: u64, at: usize) -> bool {
        self.first_global_move.is_some_and(|m| m < at)
            || self.first_move_in_comp.get(&comp).is_some_and(|&m| m < at)
    }

    /// Check whether 3D pick point `pick` lies on `line` (and `side`) of `base_idx`'s sketch.
    fn pick_matches_base_edge(
        &self,
        base_idx: usize,
        at: usize,
        line: &str,
        side: &str,
        pick: [f64; 3],
        sketch_cache: &mut HashMap<u64, SketchLines>,
    ) -> Result<PickMatch, String> {
        let Some(base) = self.features.get(base_idx) else {
            return Ok(PickMatch::Unknown);
        };
        let Some(sketch_id) = base.get("sketch").and_then(Value::as_u64) else {
            return Ok(PickMatch::Unknown);
        };
        let Some(&sketch_idx) = self.sketches.get(&sketch_id) else {
            return Ok(PickMatch::Unknown);
        };
        let Some(sketch_feat) = self.features.get(sketch_idx) else {
            return Ok(PickMatch::Unknown);
        };
        let lines = match sketch_cache.entry(sketch_id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                entry.insert(SketchLines::build(self.features, Some(sketch_idx))?)
            }
        };
        let Some(&line_idx) = lines.first_index.get(line) else {
            return Ok(PickMatch::NoMatch);
        };
        let Some((_, a, b)) = lines.lines.get(line_idx) else {
            return Ok(PickMatch::NoMatch);
        };
        let comp = component_of(base);
        if self.comp_moved_before(comp, at) || component_has_non_identity_placement(self.doc, comp)
        {
            return Ok(PickMatch::Unknown);
        }
        let Some(frame) = sketch_feat.get("plane").and_then(|p| {
            parse_plane_json(
                p,
                self.features,
                &self.first_by_id,
                component_of(sketch_feat),
                0,
            )
        }) else {
            return Ok(PickMatch::Unknown);
        };
        let flip = base.get("flip").and_then(Value::as_bool) == Some(true);
        let d = [
            pick[0] - frame.origin[0],
            pick[1] - frame.origin[1],
            pick[2] - frame.origin[2],
        ];
        let uv = [dot3(d, frame.x), dot3(d, frame.y)];
        let w = if flip {
            -dot3(d, frame.n)
        } else {
            dot3(d, frame.n)
        };
        let thickness = base_thickness_bound(self.doc, base);
        let in_plane = dist_to_segment_2d(uv, *a, *b) <= PICK_IN_PLANE_TOL;
        let height_ok = match side {
            "bottom" => w.abs() <= PICK_HEIGHT_TOL,
            "top" => (-PICK_HEIGHT_TOL..=thickness + PICK_HEIGHT_TOL).contains(&w),
            _ => false,
        };
        Ok(if in_plane && height_ok {
            PickMatch::Matches
        } else {
            PickMatch::NoMatch
        })
    }

    /// For a component-inferred base (`BaseSource::ComponentSole`), verify that feature `at`'s
    /// `k`-th saved pick point lies on `base_idx`'s `line`/`side` and does not match (or remain
    /// unprovably distinct from) any other earlier `sheet_base` with the same line id.
    fn verify_component_pick(
        &self,
        base_idx: usize,
        at: usize,
        k: usize,
        line: &str,
        side: &str,
        sketch_cache: &mut HashMap<u64, SketchLines>,
    ) -> Result<bool, String> {
        let Some(feature) = self.features.get(at) else {
            return Ok(false);
        };
        let Some(pick) = edge_pick_point(feature, k) else {
            return Ok(false);
        };
        if self.pick_matches_base_edge(base_idx, at, line, side, pick, sketch_cache)?
            != PickMatch::Matches
        {
            return Ok(false);
        }
        for &other in &self.sheet_bases {
            if other >= at || other == base_idx {
                continue;
            }
            if self.pick_matches_base_edge(other, at, line, side, pick, sketch_cache)?
                != PickMatch::NoMatch
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// How far `p` lies off the line through `s` and `e`.
fn off(p: [f64; 2], s: [f64; 2], e: [f64; 2]) -> f64 {
    let (tx, ty) = (e[0] - s[0], e[1] - s[1]);
    ((p[0] - s[0]) * ty - (p[1] - s[1]) * tx).abs() / tx.hypot(ty)
}

fn along(p: [f64; 2], q: [f64; 2], s: [f64; 2], e: [f64; 2]) -> bool {
    off(p, s, e) < 1e-6 && off(q, s, e) < 1e-6
}

/// Piecewise-linear angle parameter in `[0, 2*sqrt(2))` and signed origin offset for a segment of
/// length `len >= LONG_LINE`. Its derivative with respect to angle lies in `[sqrt(2)/2, 1]`.
fn line_key(a: [f64; 2], b: [f64; 2], len: f64) -> (f64, f64) {
    let (mut ux, mut uy) = ((b[0] - a[0]) / len, (b[1] - a[1]) / len);
    if uy < 0.0 || (uy == 0.0 && ux < 0.0) {
        ux = -ux;
        uy = -uy;
    }
    let t = if ux >= uy {
        uy
    } else if -ux >= uy {
        ANGLE_PERIOD - uy
    } else {
        std::f64::consts::SQRT_2 - ux
    };
    let (nx, ny) = (-uy, ux);
    let d = nx * (0.5 * (a[0] + b[0])) + ny * (0.5 * (a[1] + b[1]));
    (t, d)
}

struct LongLine {
    t: f64,
    d: f64,
    idx: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Alone {
    Yes,
    No,
    BudgetExhausted,
}

/// Indexed lines of one base sketch, built once and reused across all flanges on that sheet.
struct SketchLines {
    lines: Vec<(String, [f64; 2], [f64; 2])>,
    first_index: HashMap<String, usize>,
    long_lines: Vec<LongLine>,
    short_lines: Vec<usize>,
    max_coord: f64,
    alone_cache: HashMap<usize, bool>,
}

impl SketchLines {
    fn build(features: &[Value], sketch_idx: Option<usize>) -> Result<Self, String> {
        let Some(s) = sketch_idx
            .and_then(|i| features.get(i))
            .and_then(|f| f.get("sketch"))
        else {
            return Ok(Self {
                lines: Vec::new(),
                first_index: HashMap::new(),
                long_lines: Vec::new(),
                short_lines: Vec::new(),
                max_coord: 0.0,
                alone_cache: HashMap::new(),
            });
        };
        let points = s
            .get("points")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let curves = s
            .get("curves")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        if curves.len() > CEILING_CURVES {
            return Err("damaged design: sketch too large".to_owned());
        }
        let at = |c: &Value, end: &str| -> Option<[f64; 2]> {
            let pos = points
                .get(usize::try_from(c.get(end)?.as_u64()?).ok()?)?
                .get("pos")?;
            Some([pos.get(0)?.as_f64()?, pos.get(1)?.as_f64()?])
        };
        let lines: Vec<(String, [f64; 2], [f64; 2])> = curves
            .iter()
            .filter(|c| {
                kind(c) == Some("line")
                    && c.get("construction").and_then(Value::as_bool) != Some(true)
            })
            .filter_map(|c| Some((c.get("id")?.as_str()?.to_string(), at(c, "a")?, at(c, "b")?)))
            .collect();
        let mut first_index = HashMap::with_capacity(lines.len());
        let mut long_lines = Vec::with_capacity(lines.len());
        let mut short_lines = Vec::new();
        let mut max_coord = 0.0_f64;
        for (idx, (line_id, a, b)) in lines.iter().enumerate() {
            first_index.entry(line_id.clone()).or_insert(idx);
            let coords = [a[0], a[1], b[0], b[1]];
            let finite = coords.iter().all(|v| v.is_finite());
            if finite {
                max_coord = max_coord
                    .max(a[0].abs() + a[1].abs())
                    .max(b[0].abs() + b[1].abs());
            }
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            if finite && len >= LONG_LINE {
                let (t, d) = line_key(*a, *b, len);
                if t.is_finite() && d.is_finite() {
                    long_lines.push(LongLine { t, d, idx });
                    continue;
                }
            }
            short_lines.push(idx);
        }
        long_lines.sort_unstable_by(|x, y| x.t.total_cmp(&y.t).then_with(|| x.d.total_cmp(&y.d)));
        Ok(Self {
            lines,
            first_index,
            long_lines,
            short_lines,
            max_coord,
            alone_cache: HashMap::new(),
        })
    }

    fn alone(&mut self, line: &str, work: &mut usize) -> Alone {
        let Some(&idx) = self.first_index.get(line) else {
            return Alone::No;
        };
        if let Some(&cached) = self.alone_cache.get(&idx) {
            return if cached { Alone::Yes } else { Alone::No };
        }
        let Some((_, a, b)) = self.lines.get(idx) else {
            return Alone::No;
        };
        let (a, b) = (*a, *b);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if len.is_nan() || len <= 1e-9 {
            self.alone_cache.insert(idx, false);
            return Alone::No;
        }
        let lines = &self.lines;
        let check_other = |other_idx: usize, work: &mut usize| -> Option<bool> {
            let Some((other_id, p, q)) = lines.get(other_idx) else {
                return Some(false);
            };
            if other_id == line {
                return Some(false);
            }
            *work = work.saturating_add(1);
            if *work > MAX_LINE_CHECKS {
                return None;
            }
            Some(along(*p, *q, a, b) || along(a, b, *p, *q))
        };

        let finite = [a[0], a[1], b[0], b[1]].iter().all(|v| v.is_finite());
        let mut is_alone = true;
        if !finite || len < LONG_LINE {
            for other_idx in 0..self.lines.len() {
                match check_other(other_idx, work) {
                    Some(true) => {
                        is_alone = false;
                        break;
                    }
                    Some(false) => {}
                    None => return Alone::BudgetExhausted,
                }
            }
        } else {
            let (t1, d1) = line_key(a, b, len);
            if !t1.is_finite() || !d1.is_finite() {
                for other_idx in 0..self.lines.len() {
                    match check_other(other_idx, work) {
                        Some(true) => {
                            is_alone = false;
                            break;
                        }
                        Some(false) => {}
                        None => return Alone::BudgetExhausted,
                    }
                }
            } else {
                for &other_idx in &self.short_lines {
                    match check_other(other_idx, work) {
                        Some(true) => {
                            is_alone = false;
                            break;
                        }
                        Some(false) => {}
                        None => return Alone::BudgetExhausted,
                    }
                }
                if is_alone {
                    let intervals = if t1 < ANGLE_MARGIN {
                        [
                            (0.0, t1 + ANGLE_MARGIN),
                            (ANGLE_PERIOD - (ANGLE_MARGIN - t1), ANGLE_PERIOD),
                        ]
                    } else if t1 + ANGLE_MARGIN >= ANGLE_PERIOD {
                        [
                            (t1 - ANGLE_MARGIN, ANGLE_PERIOD),
                            (0.0, (t1 + ANGLE_MARGIN - ANGLE_PERIOD).max(0.0)),
                        ]
                    } else {
                        [(t1 - ANGLE_MARGIN, t1 + ANGLE_MARGIN), (1.0, 0.0)]
                    };
                    let d_margin = 1e-4 + 1e-12 * self.max_coord;
                    'intervals: for (t_lo, t_hi) in intervals {
                        if t_lo > t_hi {
                            continue;
                        }
                        let lo = self.long_lines.partition_point(|e| e.t < t_lo);
                        let hi = self.long_lines.partition_point(|e| e.t <= t_hi);
                        let slice = self.long_lines.get(lo..hi).unwrap_or(&[]);
                        if (t_lo..=t_hi).contains(&t1) {
                            let eq_lo = slice.partition_point(|e| e.t < t1);
                            let eq_hi = eq_lo
                                + slice
                                    .get(eq_lo..)
                                    .unwrap_or(&[])
                                    .partition_point(|e| e.t <= t1);
                            let before = slice.get(..eq_lo).unwrap_or(&[]);
                            let equal = slice.get(eq_lo..eq_hi).unwrap_or(&[]);
                            let after = slice.get(eq_hi..).unwrap_or(&[]);
                            let d_lo = equal.partition_point(|e| e.d < d1 - d_margin);
                            let d_hi = equal.partition_point(|e| e.d <= d1 + d_margin);
                            let near_d = equal.get(d_lo..d_hi).unwrap_or(&[]);
                            for entry in before.iter().chain(near_d).chain(after) {
                                match check_other(entry.idx, work) {
                                    Some(true) => {
                                        is_alone = false;
                                        break 'intervals;
                                    }
                                    Some(false) => {}
                                    None => return Alone::BudgetExhausted,
                                }
                            }
                        } else {
                            for entry in slice {
                                match check_other(entry.idx, work) {
                                    Some(true) => {
                                        is_alone = false;
                                        break 'intervals;
                                    }
                                    Some(false) => {}
                                    None => return Alone::BudgetExhausted,
                                }
                            }
                        }
                    }
                }
            }
        }
        self.alone_cache.insert(idx, is_alone);
        if is_alone { Alone::Yes } else { Alone::No }
    }
}

enum FacesOutcome {
    Found {
        rim: String,
        cap: String,
        used_migrated_parent: bool,
    },
    None,
    BudgetExhausted,
}

struct Sheet<'a, 'b> {
    index: &'a FeatureIndex<'a>,
    base_idx: usize,
    base: u64,
    sketch: u64,
    sketch_cache: &'b mut HashMap<u64, SketchLines>,
    first_split: &'b mut HashMap<usize, usize>,
    work: &'b mut usize,
}

impl Sheet<'_, '_> {
    fn faces(
        &mut self,
        name: &str,
        at: usize,
        edge_idx: usize,
        source: BaseSource,
        depth: usize,
    ) -> Result<FacesOutcome, String> {
        let Some((edge, side)) = name.rsplit_once(':') else {
            return Ok(FacesOutcome::None);
        };
        if !matches!(side, "top" | "bottom") || depth > DEPTH {
            return Ok(FacesOutcome::None);
        }
        let b = self.base;
        if let Some(line) = edge.strip_prefix("base:") {
            if source == BaseSource::ComponentSole
                && !self.index.verify_component_pick(
                    self.base_idx,
                    at,
                    edge_idx,
                    line,
                    side,
                    self.sketch_cache,
                )?
            {
                return Ok(FacesOutcome::None);
            }
            let sketch_idx = self.index.sketches.get(&self.sketch).copied();
            let lines = match self.sketch_cache.entry(self.sketch) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    entry.insert(SketchLines::build(self.index.features, sketch_idx)?)
                }
            };
            return Ok(match lines.alone(line, self.work) {
                Alone::Yes => FacesOutcome::Found {
                    rim: format!("F{b}:side:{line}"),
                    cap: format!("F{b}:{side}"),
                    used_migrated_parent: false,
                },
                Alone::No => FacesOutcome::None,
                Alone::BudgetExhausted => FacesOutcome::BudgetExhausted,
            });
        }
        let Some((tag, rim)) = edge.split_once(':') else {
            return Ok(FacesOutcome::None);
        };
        let Some((f, k)) = tag.strip_prefix('F').and_then(|rest| rest.split_once('.')) else {
            return Ok(FacesOutcome::None);
        };
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
        if !digits(f) || !digits(k) {
            return Ok(FacesOutcome::None);
        }
        let (Ok(f), Ok(k)) = (f.parse::<u64>(), k.parse::<usize>()) else {
            return Ok(FacesOutcome::None);
        };
        let rim = match rim {
            "far" => "far",
            "side0" => "end1",
            "side1" => "end0",
            _ => return Ok(FacesOutcome::None),
        };
        let Some(made) = self
            .index
            .first_by_id
            .get(&f)
            .copied()
            .filter(|&idx| idx < at)
        else {
            return Ok(FacesOutcome::None);
        };
        let Some(feature) = self.index.features.get(made) else {
            return Ok(FacesOutcome::None);
        };
        let Some((made_base_idx, made_source)) = self.index.base_of(made) else {
            return Ok(FacesOutcome::None);
        };
        if self.index.features.get(made_base_idx).and_then(id) != Some(b) {
            return Ok(FacesOutcome::None);
        }
        let Some(edges) = feature.get("edges").and_then(Value::as_array) else {
            return Ok(FacesOutcome::None);
        };
        if k >= edges.len() {
            return Ok(FacesOutcome::None);
        }
        let one_each = match kind(feature) {
            Some("sheet_hem") => true,
            Some("sheet_flange") => {
                let split = *self.first_split.entry(made).or_insert_with(|| {
                    edges
                        .iter()
                        .position(|e| {
                            !e.get("segments")
                                .and_then(Value::as_array)
                                .is_none_or(Vec::is_empty)
                        })
                        .unwrap_or(edges.len())
                });
                k < split
            }
            _ => false,
        };
        if !one_each {
            return Ok(FacesOutcome::None);
        }
        let Some(picked) = feature
            .get("edge_names")
            .and_then(|n| n.get(k))
            .and_then(Value::as_str)
        else {
            return Ok(FacesOutcome::None);
        };
        let (on, used_migrated_parent) = if let Some(rim_face) = migrated_rim(picked) {
            if rim_base_id(rim_face) != Some(b) {
                return Ok(FacesOutcome::None);
            }
            (rim_face.to_owned(), true)
        } else {
            match self.faces(picked, made, k, made_source, depth + 1)? {
                FacesOutcome::Found {
                    rim: parent_rim,
                    used_migrated_parent,
                    ..
                } => (parent_rim, used_migrated_parent),
                FacesOutcome::None => return Ok(FacesOutcome::None),
                FacesOutcome::BudgetExhausted => return Ok(FacesOutcome::BudgetExhausted),
            }
        };
        Ok(FacesOutcome::Found {
            rim: format!("F{f}:{rim}:{on}"),
            cap: format!("F{f}:{side}:{on}"),
            used_migrated_parent,
        })
    }

    fn renamed(
        &mut self,
        name: &str,
        at: usize,
        edge_idx: usize,
        source: BaseSource,
        v62_covered: bool,
    ) -> Result<Option<Option<String>>, String> {
        match self.faces(name, at, edge_idx, source, 0)? {
            FacesOutcome::Found {
                rim,
                cap,
                used_migrated_parent,
            } => {
                if v62_covered && !used_migrated_parent {
                    return Ok(Some(None));
                }
                let mut two = [rim, cap];
                two.sort();
                Ok(Some(Some(two.join("|"))))
            }
            FacesOutcome::None => Ok(Some(None)),
            FacesOutcome::BudgetExhausted => Ok(None),
        }
    }
}

pub fn step(v: &mut Value) -> Result<(), String> {
    let Some(features) = v.get("features").and_then(Value::as_array) else {
        return Ok(());
    };
    if features.len() > MAX_FEATURES {
        return Err("document too large".to_owned());
    }
    let has_legacy = features.iter().any(|f| {
        matches!(kind(f), Some("sheet_flange" | "sheet_hem"))
            && f.get("edge_names")
                .and_then(Value::as_array)
                .is_some_and(|names| {
                    names
                        .iter()
                        .filter_map(Value::as_str)
                        .any(is_legacy_edge_name)
                })
    });
    if !has_legacy {
        return Ok(());
    }
    let index = FeatureIndex::build(v, features)?;
    let mut sketch_cache: HashMap<u64, SketchLines> = HashMap::new();
    let mut first_split: HashMap<usize, usize> = HashMap::new();
    let mut work = 0usize;
    let mut total_edge_names = 0usize;
    let mut renamed: Vec<(usize, usize, String)> = Vec::new();
    for (at, f) in features.iter().enumerate() {
        if !matches!(kind(f), Some("sheet_flange" | "sheet_hem")) {
            continue;
        }
        let Some(names) = f.get("edge_names").and_then(Value::as_array) else {
            continue;
        };
        total_edge_names = total_edge_names.saturating_add(names.len());
        if total_edge_names > MAX_EDGE_NAMES {
            return Err("too many sheet edge names during format upgrade".to_owned());
        }
        let v62_covered = index.covered_by_v62(at);
        let Some((base_idx, source)) = index.base_of(at) else {
            continue;
        };
        let Some(base) = features.get(base_idx) else {
            continue;
        };
        let (Some(b), Some(sketch)) = (id(base), base.get("sketch").and_then(Value::as_u64)) else {
            continue;
        };
        let mut sheet = Sheet {
            index: &index,
            base_idx,
            base: b,
            sketch,
            sketch_cache: &mut sketch_cache,
            first_split: &mut first_split,
            work: &mut work,
        };
        for (k, name) in names.iter().enumerate() {
            let Some(n) = name.as_str() else { continue };
            if !is_legacy_edge_name(n) {
                continue;
            }
            if v62_covered && !is_legacy_chain_name(n) {
                continue;
            }
            match sheet.renamed(n, at, k, source, v62_covered)? {
                Some(Some(new)) => renamed.push((at, k, new)),
                Some(None) => {}
                // Work budget exhausted on an optional migration: leave the file untouched so it
                // still opens cleanly instead of refusing to load.
                None => return Ok(()),
            }
        }
    }
    if let Some(Value::Array(features)) = v.get_mut("features") {
        for (at, k, new) in renamed {
            if let Some(slot) = features
                .get_mut(at)
                .and_then(|f| f.get_mut("edge_names"))
                .and_then(|e| e.get_mut(k))
            {
                *slot = Value::String(new);
            }
        }
    }
    Ok(())
}
