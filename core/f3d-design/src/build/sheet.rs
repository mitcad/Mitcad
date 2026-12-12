// SPDX-License-Identifier: MIT
//! Sheet-metal flanges (mitcad#211) as the dump IR's sheet items
//! (`core/import/SCHEMA.md`, *Sheet metal*). Layouts follow the cadmpeg
//! format description (*BaseFlange*, *EdgeFlange*), checked on the
//! corpus's flanges; the sheet-metal rule's layout is our reading
//! *(seen)*.
//!
//! - A **base flange** (`Face<n>`): the sketch profile it selects, its
//!   thickness along the sketch's positive normal, as thick as its rule
//!   (the f64 at offset 123 of the object *(verified: equal to the rule's
//!   thickness parameter in every base flange of the corpus)*).
//! - An **edge flange** (`EdgeFlange<n>`): at `85 + S` (S is 0 or 4, the
//!   one whose marked references name the angle's and height's parameter
//!   holders) `u32` bend position (1 outside the edge, 2 inside it, 3 at
//!   it, 4 tangent to a side plane), `u32` edge count, the edge wrapper
//!   and settings references, `u32` height datum (1 the inner faces, 2 the
//!   outer ones, 3 the plane tangent to the bend's outer surface), the
//!   angle's and the height's holders, a `u32`, and 15 bytes after that
//!   `u32` the inside bend radius (f64, cm); in another layout 6 bytes
//!   after it, after the side byte and a zero byte ([`flange_radius`],
//!   mitcad#4267). The edge is its edge input,
//!   found in the history by its names as fillet edges are. Width owners
//!   (`EdgeWidth` both ways, `EdgeWidth_1` and `EdgeWidth_2` towards the
//!   edge's start and end) are distances from the edge's midpoint
//!   (mitcad#242). Before the bend position, a byte for the miter option
//!   and the list header `u32 1`, `u32 1`, `u32` edge count, `u32 3`
//!   ([`flange_miter`], mitcad#3807). The anchors read every fixed
//!   layout the description gives per record class (483 to 801 bytes,
//!   one to two edges, versions 4, 6 and 7: version 7's `u32 2` after the
//!   radius comes after everything read) *(verified: every edge flange of
//!   the reference models and the corpus, 47 records of version 6 with one
//!   anchor each)*. mitcad#4378, from cadmpeg's description *(not seen in
//!   the test sets)*: each edge's wrapper (`4A557CE2…`, version 1)
//!   counts its references at `+24` (`u32`), a control `u32` at `+28`, then
//!   the edge's main group and, with five, two boundary groups and the
//!   `EdgeOffset_1`/`EdgeOffset_2` owners (signed lengths from the two
//!   boundaries, a negative one narrowing the wall) ([`wrapper_members`]);
//!   per-edge widths (`EdgeWidth_1`/`EdgeWidth_2` pairs, the class-364
//!   `EdgeWidth` lane) are the role's owners in source order, one per
//!   edge; a to-object flange (`ToObjectOffset`) names its target by its
//!   role-`0x21` group, whose one member selects a construction plane or
//!   point.
//! - The **rule** (`B42ED662…`, one a design *(seen)*): expressions, each
//!   a `str16` and its value (f64, cm), in this order: bend radius, gap
//!   (both the thickness in every rule seen, so these two are not told
//!   apart), bend relief depth, relief remnant, then a `u32` bend relief
//!   shape (0 straight, 1 tear, 2 round) and the bend relief width
//!   (mitcad#3848 *(verified: the relief variants of the reference models,
//!   the width and depth of the one made with 2 and 1.5 thicknesses)*);
//!   then GUID texts; `u32 0`,
//!   the corner relief shape (`u32`: 0 round, 1 square, 2 tear, 3 trim
//!   to bend, mitcad#3807 *(verified: the four corner variants of the
//!   reference models)*); the corner relief size; `u32 0`; the K-factor (f64); the
//!   material's name; another expression; the thickness as a `str16` and
//!   its value, then a reference to the thickness parameter *(seen: the
//!   corpus's designs of one rule)*. A later
//!   writer keeps the K-factor in an unfold rule the rule refers to
//!   ([`UNFOLD_RULE`]): the f64 after its root part (mitcad#2117); the
//!   rule then has the material's name where the K-factor was.
//! - A **hem** (`Hem<n>`, mitcad#1364; cadmpeg's *Hem* layouts): its
//!   parameters name their roles (`HemGap`, `HemLength`, `HemRadius`,
//!   `HemAngle`, `HemSetback`) and their holders are the marked owner
//!   references of its fixed section. The section at base `b` (`85 + S`):
//!   `u32` bend position (4, tangent to the side face, the edge flange's
//!   code *(seen: every hem)*), `u32` edge count 1, the edge wrapper and
//!   settings references, then the owners from `b + 41`; after them (at
//!   `b + 66` with two owners, `b + 76` with three) a `u32` form, then a
//!   byte and the rule's inside bend radius (f64, cm).
//!   Forms: 1 open, 2 rolled, 3 double, 4 teardrop, 5 rope, 6 flat
//!   *(ours: one hem of each form in the reference models, each made as
//!   that form)*. The description carries the form by the parameter set
//!   (gap and length: open or flat; angle and radius: rolled; gap, length
//!   and radius: teardrop) and the executed transition, so the code is
//!   checked against the parameters ([`hem_form_of`], mitcad#4378): kept
//!   where both agree *(verified: all six reference hems)*, the
//!   parameters' form taken where the code is unknown or contradicts them,
//!   and where the parameters leave two forms (open or flat) both are
//!   given for the replay to tell by the file's result. The common
//!   controls at the base: the bend position (3 adjacent, 4 tangent to the
//!   side face) and the Flip byte at `b + 40` (1 reversed). The edge is
//!   its edge input, as an edge flange's.
//! - An **Unfold** (`EC187027…`, `Unfold<n>`, mitcad#2117): its input
//!   slots (`2CA5A1CD…`, as an extrusion's, [`decode::extent_slots`]) in
//!   the order the record names them: the bends' faces (role 16, a face
//!   input per bend face: both cylinders of each bend it unfolds), the
//!   stationary face (role 16, one face input) and the body (role 4); then
//!   a reference to the sheet-metal rule (`E75C86D6…`) *(seen: one Unfold,
//!   twelve bends of three edge flanges named by their 24 faces)*.
//! - A **Refold** (`483D584F…`, `Refold<n>`): one input slot, the body
//!   (role 8), and the rule's reference; it names no bend nor the Unfold
//!   (a group item of class `99F375B3…`, `UnfoldRefoldGroupMode`, pairs
//!   the two), so it closes every bend the Unfold before it opened
//!   *(seen: the Unfold's pair)*.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::super::classes::{BODY_REF, ENTITY_REF, FACE_REF};
use super::super::decode::{self, ParameterEntry, TimelineEntry};
use super::super::ir::*;
use super::super::stream::{f64_at, str16_at, u32_at};
use super::{Builder, edge_input, face_input, paramref, vertex_input};

/// The flanges' class (base and edge flanges, hems).
pub const FLANGE: &str = "7AFA0A65-B53C-472C-ACA4-5C7C0A65001C";

/// The Unfold's class (mitcad#2117).
pub const UNFOLD: &str = "EC187027-FF97-48A3-8031-F923807E630B";

/// The Refold's class (mitcad#2117).
pub const REFOLD: &str = "483D584F-29AA-46DA-ABA2-F139B0ED8100";

/// The role of an Unfold's face slots (its bends' and its stationary
/// face's).
const UNFOLD_FACES: u32 = 16;

/// The roles of a slot of the bodies an Unfold or Refold works on.
const UNFOLD_BODIES: [u32; 2] = [decode::PARTICIPANT_ROLE, decode::PARTICIPANT_ROLE_2];

/// An Unfold's inputs by their slots: the bend faces' inputs, the
/// stationary face's input and the body inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
struct UnfoldSlots {
    bends: Vec<u64>,
    stationary: u64,
    bodies: Vec<u64>,
}

/// An Unfold's slots (role, inputs) in the order its record names them:
/// the first face slot holds the bends' faces, the second the stationary
/// face (one input); the body slots the bodies.
fn unfold_slots(slots: &[(u32, Vec<u64>)]) -> Result<UnfoldSlots, String> {
    let faces: Vec<&Vec<u64>> = slots
        .iter()
        .filter(|(role, _)| *role == UNFOLD_FACES)
        .map(|(_, inputs)| inputs)
        .collect();
    let [bends, stationary] = faces.as_slice() else {
        return Err(format!(
            "{} face slots (role {UNFOLD_FACES}): the bends' and the stationary face's are \
             expected",
            faces.len()
        ));
    };
    let [stationary] = stationary.as_slice() else {
        return Err(format!(
            "its stationary face's slot holds {} inputs (one is expected)",
            stationary.len()
        ));
    };
    if bends.is_empty() {
        return Err("its bends' slot holds no face".to_owned());
    }
    Ok(UnfoldSlots {
        bends: bends.to_vec(),
        stationary: *stationary,
        bodies: unfold_bodies(slots),
    })
}

/// The inputs of the body slots of an Unfold or Refold.
fn unfold_bodies(slots: &[(u32, Vec<u64>)]) -> Vec<u64> {
    let mut out = Vec::new();
    for (_, inputs) in slots.iter().filter(|(r, _)| UNFOLD_BODIES.contains(r)) {
        for &i in inputs {
            if !out.contains(&i) {
                out.push(i);
            }
        }
    }
    out
}

/// The sheet-metal rule's class.
pub const RULE: &str = "B42ED662-8999-4C1B-A744-759D1D446D55";

/// A rule's decoded fields.
#[derive(Clone, Debug, Default)]
pub struct Rule {
    pub name: Option<String>,
    /// The expressions with their values (cm), in order.
    pub expressions: Vec<(String, f64)>,
    pub k_factor: Option<f64>,
    pub thickness: Option<u64>,
    /// The corner relief's shape where two bends meet (mitcad#3807): 0
    /// round, 1 square, 2 tear, 3 trim to bend; the `u32` right before the
    /// corner relief size's text, after a `u32 0`.
    pub corner_shape: Option<u32>,
    /// The bend relief's shape (mitcad#3848): 0 straight, 1 tear, 2 round;
    /// the `u32` right after the fourth expression's value (the relief
    /// remnant), before the relief width's text.
    pub bend_shape: Option<u32>,
    /// The bend relief width's index in [`Rule::expressions`]: the
    /// expression right after [`Rule::bend_shape`].
    pub relief_width: Option<usize>,
}

/// A rule's expressions by their index in [`Rule::expressions`] (the
/// order of every rule of the test sets, mitcad#3848): the bend radius (or
/// the gap: both are the thickness in every rule seen), the gap, the bend
/// relief depth and the relief remnant; the relief width follows the bend
/// relief shape ([`Rule::relief_width`]).
const RULE_BEND_RADIUS: usize = 0;
const RULE_RELIEF_DEPTH: usize = 2;
const RULE_RELIEF_REMNANT: usize = 3;

/// The MitCad bend relief type of a rule's bend relief shape
/// ([`Rule::bend_shape`]): straight is `rectangular`, the relief width
/// across the bend line and the depth past the setback line *(verified:
/// the variant of width 2 and depth 1.5 thicknesses, its stored body)*;
/// tear is MitCad's `slit` (the Tear bend relief, mitcad#4052), which
/// removes no material, as the file's tear does: at a concave corner the
/// flange ends the relief's width short of the corner and the tear is cut
/// at its end (`relieve_ends`, mitcad#4446) *(verified: the tear
/// variant's stored body, the flange 47.5 mm of the 50 mm edge, the tear
/// 0.01 mm wide beside its end, the material up to the corner flat,
/// 0.039 cm³ more than the straight one's)*; round is not taken over.
pub fn bend_relief_type(shape: u32) -> Option<&'static str> {
    match shape {
        0 => Some("rectangular"),
        1 => Some("slit"),
        _ => None,
    }
}

/// A rule's bend relief shape by its name.
fn bend_shape_name(shape: u32) -> &'static str {
    match shape {
        0 => "straight",
        1 => "tear",
        _ => "round",
    }
}

/// The MitCad corner relief type of a rule's corner relief shape
/// ([`Rule::corner_shape`]): the square is a square of the size centred
/// where the bends' centre lines cross in the flat pattern, as
/// `sheet_corner_relief`'s `rectangular` is *(verified: the square's
/// stored body, its square of 4 thicknesses centred there)*; the round one
/// is `round`, a disc of the size about the same point (the import cuts it
/// at a Trim to Bend corner, mitcad#4385); tear and trim to bend have none
/// (the flange's corner shape is theirs).
pub fn corner_relief_type(shape: u32) -> Option<&'static str> {
    match shape {
        0 => Some("round"),
        1 => Some("rectangular"),
        _ => None,
    }
}

/// An edge flange's miter option (mitcad#3807): the byte (1 on, 0 off)
/// before the list header `u32 1`, `u32 1`, `u32` edge count, `u32 3`
/// that comes before the bend position's `u32` (at `q`) *(seen: 64 bytes
/// before it with one edge, 80 with two; 1 in every flange of the test
/// sets but the variant made without the option, 0 there)*. None where
/// the header is not found.
fn flange_miter(d: &[u8], q: usize, edges: u32) -> Option<bool> {
    (q.saturating_sub(400)..q)
        .rev()
        .find(|&b| {
            matches!(d.get(b), Some(0 | 1))
                && u32_at(d, b + 1) == Some(1)
                && u32_at(d, b + 5) == Some(1)
                && u32_at(d, b + 9) == Some(edges)
                && u32_at(d, b + 13) == Some(3)
        })
        .map(|b| d[b] == 1)
}

/// An edge flange's edge wrapper (mitcad#4378, cadmpeg's two-offset
/// wrapper): one per edge, its main group and, with offsets, the two
/// boundary groups and the two offset owners.
pub const EDGE_WRAPPER: &str = "4A557CE2-375C-4F69-AA76-2403109F1491";

/// The role of an edge flange's target group, the object a to-object
/// flange runs to (cadmpeg's role `0x21`, mitcad#4378).
const TARGET_ROLE: u32 = 0x21;

/// The signed offset owners' roles of an edge wrapper, from the first and
/// the second boundary (mitcad#4378).
const OFFSET_ROLES: [&str; 2] = ["EdgeOffset_1", "EdgeOffset_2"];

/// An edge wrapper's counted references (mitcad#4378): after its root part
/// (ending at `root`) three zero bytes, the `u32` count (`+24` with the
/// usual header), a control `u32`, then the references, each a marked one
/// (`at` gives its id and end) or a null one (one zero byte): the main
/// group, and with five the first and second boundary groups and the first
/// and second offset owners *(the description; seen with one, the main
/// group, in every flange of the reference models)*. None where the frame
/// is not so.
fn wrapper_members(
    d: &[u8],
    root: usize,
    at: &dyn Fn(usize) -> Option<(u64, usize)>,
) -> Option<Vec<Option<u64>>> {
    if d.get(root..root + 3)? != [0, 0, 0] {
        return None;
    }
    let n = u32_at(d, root + 3).filter(|&n| n <= 16)?;
    let mut q = root + 11;
    let mut out = Vec::new();
    for _ in 0..n {
        if let Some((id, end)) = at(q) {
            out.push(Some(id));
            q = end;
        } else if d.get(q) == Some(&0) {
            out.push(None);
            q += 1;
        } else {
            return None;
        }
    }
    out.first().copied().flatten().map(|_| out)
}

/// An edge flange's inside bend radius (cm) by its section's anchor `p`
/// (the angle owner's reference): the f64 at `p + 37`, 15 bytes after the
/// `u32` that follows the owners; in the layout of GitHub #1473's flanges
/// (mitcad#4267) the f64 right after the side byte and one zero byte, at
/// `p + 28` *(seen: all four flanges there, the rule's 0.1 cm, with the
/// bytes of a reference at `p + 37`, read as 7e-304)*. A radius is between
/// 1e-6 and 1e4 cm.
fn flange_radius(d: &[u8], p: usize) -> Option<f64> {
    let plausible = |r: &f64| r.is_finite() && (1e-6..1e4).contains(r);
    f64_at(d, p + 37)
        .filter(plausible)
        .or_else(|| f64_at(d, p + 28).filter(|r| d.get(p + 27) == Some(&0) && plausible(r)))
}

/// A rule's corner relief shape by its name in the IR (`corner_shape` of
/// an edge flange, `core/import/SCHEMA.md`).
pub fn corner_shape_name(shape: u32) -> &'static str {
    match shape {
        0 => "round",
        1 => "square",
        2 => "tear",
        _ => "trim_to_bend",
    }
}

/// The expressions of a rule: `str16` texts followed by an f64, read
/// from the start of the object; GUID texts and others are passed over.
fn rule(d: &[u8]) -> Rule {
    let mut r = Rule::default();
    let mut p = 0;
    let mut texts: Vec<(String, usize, usize)> = Vec::new();
    while p + 4 <= d.len() {
        match str16_at(d, p) {
            Some((s, end))
                if !s.is_empty() && s.len() < 256 && s.chars().all(|c| !c.is_control()) =>
            {
                texts.push((s, p, end));
                p = end;
            }
            _ => p += 1,
        }
    }
    // Each expression's text start and end.
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (s, start, end) in &texts {
        let is_guid = s.len() == 36 && s.chars().filter(|&c| c == '-').count() == 4;
        if is_guid {
            continue;
        }
        if let Some(v) = f64_at(d, *end).filter(|v| v.is_finite() && *v > 1e-9 && *v < 1e4) {
            r.expressions.push((s.clone(), v));
            spans.push((*start, *end));
        }
    }
    // The bend relief's shape and width (mitcad#3848): the `u32` right
    // after the relief remnant's value, then the width's text *(verified:
    // 0, 1 and 2 in the straight, tear and round variants of the reference
    // models; the width "Thickness * 2" there in the variant made so)*.
    if let Some(&(_, end)) = spans.get(RULE_RELIEF_REMNANT) {
        let at = end + 8;
        let width = spans.iter().position(|&(start, _)| start == at + 4);
        let shape = u32_at(d, at).filter(|s| *s <= 2);
        if let (Some(k), Some(s)) = (width, shape) {
            r.bend_shape = Some(s);
            r.relief_width = Some(k);
        }
    }
    // The K-factor: the f64 four bytes after the corner relief size's
    // value in version 302, directly after it in version 330. The material
    // name follows the K-factor in both layouts (mitcad#4241, mitcad#4267;
    // all five rules of GitHub #1473 hold 0.44). A writer that keeps the
    // K-factor in a separate unfold rule (`UNFOLD_RULE`, mitcad#2117)
    // writes the material name in its place.
    if let Some((_, start, end)) = texts.iter().find(|(s, _, _)| s.contains("* 4")) {
        let named_k = |at: usize| {
            let named_after = texts.iter().any(|(_, p, _)| *p == at + 8);
            f64_at(d, at).filter(|k| named_after && plausible_k(*k))
        };
        r.k_factor = named_k(end + 8 + 4).or_else(|| named_k(end + 8));
        // The corner relief's shape: the `u32` before the size's text,
        // after a `u32 0` *(seen: 0 to 3 in the four corner variants of
        // the reference models, 3 in every other rule)*; in a rule of
        // version 330 after another `u32` that follows the relief width's
        // value (no GUID text between) *(seen: 6, then 3)*.
        let after_width = |q: usize| {
            r.relief_width
                .and_then(|k| spans.get(k))
                .is_some_and(|&(_, e)| e + 8 == q)
        };
        r.corner_shape = start
            .checked_sub(8)
            .filter(|&q| u32_at(d, q) == Some(0) || after_width(q))
            .and_then(|q| u32_at(d, q + 4))
            .filter(|s| *s <= 3);
    }
    r.name = texts
        .iter()
        .rev()
        .find(|(s, _, _)| s.contains('('))
        .map(|(s, _, _)| s.clone());
    r
}

/// The unfold rule a sheet-metal rule refers to (mitcad#2117; the class of
/// `Linear (k=0.44)`): the K-factor its own record holds.
pub const UNFOLD_RULE: &str = "B4439D38-AFFE-464E-A4CB-CD6620BEBB78";

/// A K-factor a record can hold: between 0.001 and 1 (a value read from
/// other bytes is far off it).
fn plausible_k(k: f64) -> bool {
    (1e-3..=1.0).contains(&k)
}

/// The Sheet Rules command's default K-factor (`app/commands/SheetCommands.cpp`,
/// the K-Factor input).
const DEFAULT_K_FACTOR: f64 = 0.44;

/// A rule's K-factor in the IR (`{value}`); one that is not read takes the
/// Sheet Rules default (mitcad#4241), so the import builds the sheet metal
/// with it instead of failing every sheet item, and `inferred` names it.
fn k_factor_json(k: Option<f64>, inferred: &mut Vec<String>) -> Value {
    let k = k.unwrap_or_else(|| {
        inferred.push(format!(
            "k_factor: not read; the Sheet Rules default {DEFAULT_K_FACTOR} is taken"
        ));
        DEFAULT_K_FACTOR
    });
    json!({"value": k})
}

/// An unfold rule's K-factor: the f64 right after its root part (`start`),
/// else the `k=` its name gives (`Linear (k=0.44)`) *(seen: one such
/// rule, both 0.44)*.
fn unfold_rule_k(d: &[u8], start: usize) -> Option<f64> {
    if let Some(k) = f64_at(d, start).filter(|k| plausible_k(*k)) {
        return Some(k);
    }
    let mut p = start;
    while p + 4 <= d.len() {
        match str16_at(d, p) {
            Some((s, end)) if !s.is_empty() && s.len() < 256 => {
                if let Some(k) = s
                    .split("k=")
                    .nth(1)
                    .and_then(|t| t.trim_end_matches(')').trim().parse::<f64>().ok())
                    .filter(|k| plausible_k(*k))
                {
                    return Some(k);
                }
                p = end;
            }
            _ => p += 1,
        }
    }
    None
}

/// A hem's form by its code (the module's notes).
fn hem_form(code: u32) -> Option<&'static str> {
    Some(match code {
        1 => "open",
        2 => "rolled",
        3 => "double",
        4 => "teardrop",
        5 => "rope",
        6 => "flat",
        _ => return None,
    })
}

/// The parameter roles each hem form owns, in their sorted order.
fn hem_roles(form: &str) -> &'static [&'static str] {
    match form {
        "open" | "flat" => &["HemGap", "HemLength"],
        "rolled" => &["HemAngle", "HemRadius"],
        "teardrop" | "rope" => &["HemGap", "HemLength", "HemRadius"],
        "double" => &["HemGap", "HemLength", "HemSetback"],
        _ => &[],
    }
}

/// Every hem form, in the order of their codes.
const HEM_FORMS: [&str; 6] = ["open", "rolled", "double", "teardrop", "rope", "flat"];

/// A hem's forms by its stored form code and its parameters' roles (in
/// their sorted order, mitcad#4378): the code's form where its parameters
/// are that form's; else the forms whose parameters they are (the
/// parameter set carries the form, cadmpeg's *Hem*), with a note on why
/// the code was not taken. Two forms where the parameters leave both (gap
/// and length: open or flat; gap, length and radius: teardrop or rope),
/// for the replay to tell by the file's result.
fn hem_form_of(code: u32, roles: &[&str]) -> Result<(Vec<&'static str>, Option<String>), String> {
    let allowed: Vec<&'static str> = HEM_FORMS
        .into_iter()
        .filter(|f| hem_roles(f) == roles)
        .collect();
    if allowed.is_empty() {
        return Err("its parameters are those of no hem form".to_owned());
    }
    let why = match hem_form(code) {
        Some(f) if allowed.contains(&f) => return Ok((vec![f], None)),
        Some(f) => format!("its stored form ({f}) is not the form of its parameters"),
        None => "its stored form is not known".to_owned(),
    };
    let note = if allowed.len() == 1 {
        format!("{why}; its parameters make it {}", allowed[0])
    } else {
        format!(
            "{why}; its parameters make it {}, told apart by the file's result",
            allowed.join(" or ")
        )
    };
    Ok((allowed, Some(note)))
}

/// The fields of a hem's fixed section.
#[derive(Clone, Debug, PartialEq)]
struct HemSection {
    /// The bend position (the edge flange's codes).
    position: u32,
    /// The form's code.
    form: u32,
    /// The rule's inside bend radius (cm).
    rule_radius: f64,
    /// The Flip byte at `b + 40` (cadmpeg's common Hem controls): the hem
    /// folds to the other side.
    flip: bool,
}

/// A hem's fixed section: the one base `b` with the edge count 1 at
/// `b + 4`, marked references at `b + 8` and `b + 19`, and each of the
/// owners (the hem parameters' holders) once among the references from
/// `b + 40` to `b + 66`; `at` reads the marked reference at an offset.
fn hem_section(
    d: &[u8],
    at: &dyn Fn(usize) -> Option<u64>,
    owners: &[u64],
) -> Result<HemSection, String> {
    let tail = match owners.len() {
        2 => 66,
        3 => 76,
        n => return Err(format!("{n} parameter owners: no hem layout has them")),
    };
    let fits: Vec<usize> = (0..d.len().saturating_sub(tail + 13))
        .filter(|&b| {
            u32_at(d, b + 4) == Some(1)
                && at(b + 8).is_some()
                && at(b + 19).is_some()
                && owners
                    .iter()
                    .all(|&o| (b + 40..=b + 66).filter(|&q| at(q) == Some(o)).count() == 1)
        })
        .collect();
    let [b] = fits.as_slice() else {
        return Err(format!(
            "its fixed section was not found ({} fits)",
            fits.len()
        ));
    };
    let b = *b;
    let position = u32_at(d, b).ok_or("no bend position")?;
    let form = u32_at(d, b + tail).ok_or("no form")?;
    let rule_radius = f64_at(d, b + tail + 5)
        .filter(|r| r.is_finite() && *r > 0.0)
        .ok_or("no inside bend radius")?;
    let flip = match d.get(b + 40) {
        Some(0) => false,
        Some(1) => true,
        _ => return Err("its flip byte is not known".to_owned()),
    };
    Ok(HemSection {
        position,
        form,
        rule_radius,
        flip,
    })
}

impl Builder<'_> {
    /// The design's sheet-metal rule.
    pub(super) fn sheet_rule(&self) -> Option<Rule> {
        let o = self.seg.objects_of(RULE).next()?;
        let d = self.seg.data(o);
        let mut r = rule(d);
        let refs = self.seg.ref_ids(d);
        r.thickness = refs
            .iter()
            .copied()
            .find(|id| self.dec.parameters.iter().any(|p| p.id == *id));
        // The K-factor of the unfold rule it refers to, where it has one
        // (mitcad#2117).
        if let Some(k) = refs
            .iter()
            .find(|id| self.seg.guid_of(**id) == Some(UNFOLD_RULE))
            .and_then(|&id| {
                let u = self.seg.data_of(id);
                unfold_rule_k(u, self.seg.root_part(u)?.end)
            })
        {
            r.k_factor = Some(k);
        }
        Some(r)
    }

    /// The rule as the IR's rules: its thickness parameter, and the other
    /// fields as expressions of it.
    fn sheet_rules_json(&self) -> Value {
        let Some(rule) = self.sheet_rule() else {
            return json!({"inferred": ["the design's sheet-metal rule was not found"]});
        };
        let thickness = rule
            .thickness
            .and_then(|id| self.dec.parameters.iter().find(|p| p.id == id));
        let mut inferred =
            vec!["corner_relief.depth: the rule has none (MitCad does not use it)".to_owned()];
        // The bend relief's shape (mitcad#3848): straight is MitCad's
        // rectangular relief, tear its Tear (`slit`, mitcad#4446); round is
        // cut as a rectangular one.
        match rule.bend_shape {
            None => inferred
                .push("bend_relief.type: the rule's bend relief shape is not decoded".to_owned()),
            Some(s) if bend_relief_type(s).is_none() => inferred.push(format!(
                "bend_relief.type: the rule's {} bend relief is cut as a rectangular one",
                bend_shape_name(s)
            )),
            Some(_) => {}
        }
        // The corner relief's shape (mitcad#3807): round and square have
        // MitCad types; tear and trim to bend have none, so the type stays
        // round there, unused.
        let corner_type = rule.corner_shape.and_then(corner_relief_type);
        match rule.corner_shape {
            None => inferred.push("corner_relief.type: the rule's shape is not decoded".to_owned()),
            Some(s) if corner_type.is_none() => inferred.push(format!(
                "corner_relief.type: the rule's {} corner has no MitCad relief type",
                corner_shape_name(s).replace('_', " ")
            )),
            Some(_) => {}
        }
        // An expression of the rule in the thickness parameter's name.
        let expr = |k: usize, what: &str, inferred: &mut Vec<String>| -> Value {
            match (rule.expressions.get(k), thickness) {
                (Some((text, value)), Some(t)) => {
                    let e = text.replace("Thickness", &t.name);
                    json!({"kind": "parameter", "expression": e, "value": value,
                           "_rule_expression": text})
                }
                _ => {
                    inferred.push(format!("{what}: not read"));
                    Value::Null
                }
            }
        };
        let bend_radius = expr(RULE_BEND_RADIUS, "bend_radius", &mut inferred);
        // The relief width after the bend relief's shape (mitcad#3848); a
        // rule of another layout keeps the thickness, the width of every
        // rule's default, as an inferred value.
        let relief_width = match rule.relief_width {
            Some(k) => expr(k, "bend_relief.width", &mut inferred),
            None => {
                inferred.push(
                    "bend_relief.width: not found in the rule; the thickness is taken".to_owned(),
                );
                json!(thickness.map(paramref))
            }
        };
        let relief_depth = expr(RULE_RELIEF_DEPTH, "bend_relief.depth", &mut inferred);
        let corner = rule
            .expressions
            .iter()
            .position(|(s, _)| s.contains("* 4"))
            .map_or(Value::Null, |k| {
                expr(k, "corner_relief.width", &mut inferred)
            });
        let mut out = json!({
            "name": rule.name,
            "thickness": thickness.map(paramref),
            "bend_radius": bend_radius,
            "bend_relief": {
                "type": rule.bend_shape.and_then(bend_relief_type).unwrap_or("rectangular"),
                "width": relief_width,
                "depth": relief_depth,
            },
            "corner_relief": {"type": corner_type.unwrap_or("round"), "width": corner, "depth": corner},
        });
        out["k_factor"] = k_factor_json(rule.k_factor, &mut inferred);
        out["inferred"] = json!(inferred);
        out
    }

    /// A flange item: a base flange, an edge flange or a hem.
    pub(super) fn flange(
        &self,
        it: &TimelineEntry,
        rl: &BTreeMap<&str, Vec<&ParameterEntry>>,
    ) -> Detail {
        let mut map = Map::new();
        let sheet = if rl.contains_key("FlangeHeight") {
            self.edge_flange(it, rl)
        } else if rl.keys().any(|k| k.starts_with("Hem")) {
            self.hem(it, rl)
        } else {
            Ok(self.base_flange(it))
        };
        match sheet {
            Ok(s) => {
                map.insert("sheet".to_owned(), s);
            }
            Err(e) => {
                map.insert("_sheet_error".to_owned(), json!(e));
            }
        }
        Detail::Other(map)
    }

    fn base_flange(&self, it: &TimelineEntry) -> Value {
        let mut s = json!({
            "kind": "face",
            "operation": "NewBodyFeatureOperation",
            "along_sketch_normal": true,
            "rules": self.sheet_rules_json(),
        });
        // Its profile's sketch (one profile a loop list names).
        let profile = self.profiles(it.id).or_else(|| {
            let sketch = self.profile_sketch(it.id)?;
            let f = self.feat_of_sk.get(&sketch).copied();
            Some(vec![Reference::Profile(ProfileRef {
                sketch: Some(self.name(f)),
                sketch_timeline_index: Some(self.pos(f)),
                ..ProfileRef::default()
            })])
        });
        if let Some(p) = profile {
            s["profile"] = serde_json::to_value(&p).expect("serializes");
        }
        if let Some(loops) = self.profile_loops(it.id) {
            s["_f3d_profile_loops"] = loops;
        }
        // Its own thickness (offset 123), which is the rule's.
        if let Some(t) = f64_at(self.seg.data_of(it.id), 123) {
            s["_thickness"] = json!(t);
        }
        s
    }

    fn edge_flange(
        &self,
        it: &TimelineEntry,
        rl: &BTreeMap<&str, Vec<&ParameterEntry>>,
    ) -> Result<Value, String> {
        let seg = self.seg;
        let d = seg.data_of(it.id);
        let first = |role: &str| rl.get(role).and_then(|v| v.first()).copied();
        let angle = first("FlangeAngle").ok_or("no angle")?;
        let height = first("FlangeHeight").ok_or("no height")?;
        // The section is found by the marked angle and height owners (the
        // parameters' holders), one after the other at `p`: before them
        // the height datum, the settings reference, one wrapper reference
        // per edge, the edge count and the bend position; after them a
        // u32 and, 15 bytes after it, the radius.
        let at = |p: usize| seg.ref_at(d, p).map(|r| r.id);
        let anchors: Vec<usize> = (0..d.len().saturating_sub(22))
            .filter(|&p| at(p) == angle.holder && at(p + 11) == height.holder)
            .collect();
        let [p] = anchors.as_slice() else {
            return Err(format!(
                "its fixed section was not found ({} fits)",
                anchors.len()
            ));
        };
        let p = *p;
        let datum = u32_at(d, p.checked_sub(4).ok_or("no datum")?).ok_or("no height datum")?;
        let wrappers = |e: usize| p.checked_sub(15 + 11 * e + 4);
        let edges = (1..=8usize)
            .find(|&e| {
                wrappers(e).and_then(|q| u32_at(d, q)) == Some(e as u32)
                    && (0..e).all(|k| at(wrappers(e).unwrap_or(0) + 4 + 11 * k).is_some())
            })
            .ok_or("its edge count was not found")?;
        let q = wrappers(edges)
            .and_then(|w| w.checked_sub(4))
            .ok_or("no position")?;
        let position = u32_at(d, q).ok_or("no bend position")?;
        let miter = flange_miter(d, q, edges as u32);
        // Each edge's wrapper, in edge order (mitcad#4378).
        let wrapper_ids: Vec<u64> = (0..edges).filter_map(|k| at(q + 8 + 11 * k)).collect();
        let edge_offsets = self.edge_offsets(&wrapper_ids, rl)?;
        let to = self.flange_target(it, first("ToObjectOffset"))?;
        let edges = edges as u32;
        // The byte four after the u32 after the owners: 1 when the flange
        // turns to the other side *(seen: 0 or 1)*.
        let flip = match d.get(p + 26) {
            Some(0) => false,
            Some(1) => true,
            other => return Err(format!("its side byte {other:?} is not known")),
        };
        let radius = flange_radius(d, p).ok_or("no inside bend radius")?;
        let position = match position {
            1 => "outside",
            2 => "inside",
            3 => "adjacent",
            4 => "tangent",
            other => return Err(format!("bend position {other} is not known")),
        };
        let mode = match datum {
            1 => "inner",
            2 => "outer",
            3 => "tangent",
            other => return Err(format!("height datum {other} is not known")),
        };
        let edge_inputs: Vec<Reference> = self
            .item_inputs(it)
            .into_iter()
            .filter_map(|i| edge_input(seg, i))
            .collect();
        // The width owners of each role in source order, one per edge where
        // a flange on several edges has one per edge (cadmpeg's class-364
        // `EdgeWidth` lane and class-325/334 `EdgeWidth_1`/`EdgeWidth_2`
        // pairs, mitcad#4378); one owner of a role is every edge's.
        let widths: Vec<Value> = ["EdgeWidth", "EdgeWidth_1", "EdgeWidth_2"]
            .iter()
            .flat_map(|k| {
                rl.get(k)
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(move |(e, p)| json!({"role": k, "parameter": paramref(p), "edge": e}))
            })
            .collect();
        let radius = match first("BendRadius") {
            Some(p) => serde_json::to_value(paramref(p)).expect("serializes"),
            None => json!({"value": radius, "from_rule": true}),
        };
        // The rule's corner relief shape, for the corners its walls make
        // (mitcad#3807).
        let corner_shape = self
            .sheet_rule()
            .and_then(|r| r.corner_shape)
            .map(corner_shape_name);
        let mut out = json!({
            "kind": "flange",
            "operation": "JoinFeatureOperation",
            "edges": edges,
            "edge": edge_inputs.first(),
            // Every edge input: per edge its group's operand, then the
            // aggregate group's (cadmpeg), so each edge may come twice.
            "edge_list": edge_inputs,
            "position": position,
            "length_mode": mode,
            "flip": flip,
            "angle": paramref(angle),
            "length": paramref(height),
            "radius": radius,
            "widths": widths,
            "miter": miter,
            "corner_shape": corner_shape,
        });
        if !edge_offsets.is_empty() {
            out["edge_offsets"] = json!(edge_offsets);
        }
        if let Some(to) = to {
            out["to"] = to;
        }
        Ok(out)
    }

    /// The signed offsets of each edge's wall ends (mitcad#4378): per
    /// edge wrapper of five references its `EdgeOffset_1`/`EdgeOffset_2`
    /// owners (the parameters whose holders they are) and the objects its
    /// two boundary groups select (none: the edge's own end), as
    /// `{"edge", "first", "second", "first_boundary", "second_boundary"}`.
    /// Empty where no wrapper has offsets; an error where the flange owns
    /// offsets its wrappers do not name.
    fn edge_offsets(
        &self,
        wrappers: &[u64],
        rl: &BTreeMap<&str, Vec<&ParameterEntry>>,
    ) -> Result<Vec<Value>, String> {
        let seg = self.seg;
        let owned: Vec<&ParameterEntry> = OFFSET_ROLES
            .iter()
            .flat_map(|r| rl.get(r).into_iter().flatten().copied())
            .collect();
        let at = |d: &[u8], p: usize| seg.ref_at(d, p).map(|r| (r.id, r.end));
        let mut out = Vec::new();
        let mut named = 0;
        for (e, &w) in wrappers.iter().enumerate() {
            if seg.guid_of(w) != Some(EDGE_WRAPPER) {
                continue;
            }
            let d = seg.data_of(w);
            let Some(root) = seg.root_part(d) else {
                continue;
            };
            let Some(members) = wrapper_members(d, root.end, &|p| at(d, p)) else {
                continue;
            };
            let [_, b1, b2, o1, o2] = members.as_slice() else {
                continue;
            };
            let owner = |o: &Option<u64>, role: &str| -> Result<Value, String> {
                let Some(o) = o else {
                    return Ok(Value::Null);
                };
                let p = rl
                    .get(role)
                    .into_iter()
                    .flatten()
                    .find(|p| p.holder == Some(*o))
                    .ok_or("an offset of an edge's wall end has no parameter")?;
                Ok(serde_json::to_value(paramref(p)).expect("serializes"))
            };
            let first = owner(o1, OFFSET_ROLES[0])?;
            let second = owner(o2, OFFSET_ROLES[1])?;
            named += usize::from(!first.is_null()) + usize::from(!second.is_null());
            out.push(json!({
                "edge": e,
                "first": first,
                "second": second,
                "first_boundary": self.boundary_object(*b1)?,
                "second_boundary": self.boundary_object(*b2)?,
            }));
        }
        if named < owned.len() {
            return Err(format!(
                "{} of its {} wall-end offsets were found in its edges' wrappers",
                named,
                owned.len()
            ));
        }
        Ok(out)
    }

    /// The object a boundary or target group selects (mitcad#4378): its one
    /// member as a face, vertex or edge input, or a construction plane or
    /// point; null for no group or an empty one.
    fn boundary_object(&self, group: Option<u64>) -> Result<Value, String> {
        let seg = self.seg;
        let Some(group) = group else {
            return Ok(Value::Null);
        };
        let d = seg.data_of(group);
        let members = seg
            .root_part(d)
            .and_then(|r| seg.ref_list_at(d, r.end))
            .map(|(m, _)| m)
            .ok_or("a group of its offsets or target was not read")?;
        let input = match members.as_slice() {
            [] => return Ok(Value::Null),
            [one] => *one,
            _ => return Err("a group of its offsets or target selects several objects".to_owned()),
        };
        let r = match seg.guid_of(input) {
            Some(FACE_REF) => face_input(seg, input)
                .or_else(|| vertex_input(seg, input))
                .or_else(|| edge_input(seg, input)),
            Some(ENTITY_REF) => self.entity_target(input),
            _ => None,
        }
        .ok_or("the object a group of its offsets or target selects was not decoded")?;
        Ok(serde_json::to_value(r).expect("serializes"))
    }

    /// A to-object flange's target (mitcad#4378): the one object its
    /// role-`0x21` group selects (a construction plane or point) and the
    /// `ToObjectOffset` parameter, as `{"target", "offset"}`; none for a
    /// flange of a distance.
    fn flange_target(
        &self,
        it: &TimelineEntry,
        offset: Option<&ParameterEntry>,
    ) -> Result<Option<Value>, String> {
        let Some(offset) = offset else {
            return Ok(None);
        };
        let group = decode::extent_slots(self.seg, it.id)
            .into_iter()
            .find(|s| s.role == TARGET_ROLE)
            .ok_or("the object it runs to has no group")?;
        let target = self.boundary_object(Some(group.id))?;
        if target.is_null() {
            return Err("the object it runs to is not selected".to_owned());
        }
        Ok(Some(json!({"target": target, "offset": paramref(offset)})))
    }

    /// A hem (mitcad#1364): its form, bend position, edge and the
    /// parameters its form owns.
    fn hem(
        &self,
        it: &TimelineEntry,
        rl: &BTreeMap<&str, Vec<&ParameterEntry>>,
    ) -> Result<Value, String> {
        let seg = self.seg;
        let d = seg.data_of(it.id);
        let params: Vec<(&str, &ParameterEntry)> = rl
            .iter()
            .filter(|(role, _)| role.starts_with("Hem"))
            .flat_map(|(role, ps)| ps.iter().map(move |p| (*role, *p)))
            .collect();
        let owners: Vec<u64> = params
            .iter()
            .map(|(_, p)| p.holder)
            .collect::<Option<Vec<u64>>>()
            .ok_or("a hem parameter without its holder")?;
        let at = |p: usize| seg.ref_at(d, p).map(|r| r.id);
        let section = hem_section(d, &at, &owners)?;
        // The form: the stored code checked against the parameters
        // (mitcad#4378).
        let roles: Vec<&str> = params.iter().map(|(role, _)| *role).collect();
        let (forms, form_note) = hem_form_of(section.form, &roles)?;
        let form = forms[0];
        // Bend position 3 is Adjacent (cadmpeg's common Hem controls).
        let position = match section.position {
            3 => "adjacent",
            4 => "tangent",
            other => return Err(format!("hem bend position {other}: not seen")),
        };
        let edge_inputs: Vec<Reference> = self
            .item_inputs(it)
            .into_iter()
            .filter_map(|i| edge_input(seg, i))
            .collect();
        let mut out = json!({
            "kind": "hem",
            "operation": "JoinFeatureOperation",
            "form": form,
            "edges": 1,
            "edge": edge_inputs.first(),
            // Its edge input: the group's operand, then the aggregate
            // group's (cadmpeg), so the edge may come twice.
            "edge_list": edge_inputs,
            "position": position,
            "flip": section.flip,
            "rule_radius": {"value": section.rule_radius, "from_rule": true},
        });
        // Forms the parameters leave open, each for the replay to try, and
        // why the stored code was not taken (mitcad#4378).
        if forms.len() > 1 {
            out["forms"] = json!(forms);
        }
        if let Some(note) = form_note {
            out["form_note"] = json!(note);
        }
        for (role, key) in [
            ("HemGap", "gap"),
            ("HemLength", "length"),
            ("HemRadius", "hem_radius"),
            ("HemAngle", "hem_angle"),
            ("HemSetback", "setback"),
        ] {
            if let Some((_, p)) = params.iter().find(|(r, _)| *r == role) {
                out[key] = serde_json::to_value(paramref(p)).expect("serializes");
            }
        }
        Ok(out)
    }

    /// An Unfold or Refold item (mitcad#2117): the faces and body its slots
    /// name, as a sheet item (`unfold`, `refold`).
    pub(super) fn unfold_refold(&self, it: &TimelineEntry) -> Detail {
        let mut map = Map::new();
        let sheet = if it.class == REFOLD {
            self.refold(it)
        } else {
            self.unfold(it)
        };
        match sheet {
            Ok(s) => {
                map.insert("sheet".to_owned(), s);
            }
            Err(e) => {
                map.insert("_sheet_error".to_owned(), json!(e));
            }
        }
        Detail::Other(map)
    }

    /// The slots an item names, as (role, inputs).
    fn item_slots(&self, it: &TimelineEntry) -> Vec<(u32, Vec<u64>)> {
        decode::extent_slots(self.seg, it.id)
            .into_iter()
            .map(|s| (s.role, s.inputs))
            .collect()
    }

    /// The body references of body inputs (a body slot's).
    fn unfold_body_refs(&self, inputs: &[u64]) -> Vec<Reference> {
        inputs
            .iter()
            .filter(|&&i| self.seg.guid_of(i) == Some(BODY_REF))
            .filter_map(|&i| self.body_input(i))
            .collect()
    }

    fn unfold(&self, it: &TimelineEntry) -> Result<Value, String> {
        let slots = unfold_slots(&self.item_slots(it))?;
        // A face input by its names (its geometry found in the history
        // before the item, `super::super::inputs`).
        let face = |i: u64, what: &str| -> Result<Reference, String> {
            if self.seg.guid_of(i) != Some(FACE_REF) {
                return Err(format!("{what} is no face input"));
            }
            face_input(self.seg, i).ok_or_else(|| format!("{what}'s names do not decode"))
        };
        let stationary = face(slots.stationary, "its stationary face")?;
        let bends: Vec<Reference> = slots
            .bends
            .iter()
            .enumerate()
            .map(|(k, &i)| face(i, &format!("bend face {}", k + 1)))
            .collect::<Result<_, _>>()?;
        let mut out = json!({
            "kind": "unfold",
            "stationary": stationary,
            "bends": bends,
        });
        let bodies = self.unfold_body_refs(&slots.bodies);
        if !bodies.is_empty() {
            out["participantBodies"] = json!(bodies);
        }
        Ok(out)
    }

    fn refold(&self, it: &TimelineEntry) -> Result<Value, String> {
        let slots = self.item_slots(it);
        if slots.iter().any(|(role, _)| *role == UNFOLD_FACES) {
            return Err("a refold that names faces (bends of its own): not seen".to_owned());
        }
        let mut out = json!({"kind": "refold"});
        let bodies = self.unfold_body_refs(&unfold_bodies(&slots));
        if !bodies.is_empty() {
            out["participantBodies"] = json!(bodies);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn str16(s: &str) -> Vec<u8> {
        let mut b = (s.encode_utf16().count() as u32).to_le_bytes().to_vec();
        b.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
        b
    }

    /// A rule's expressions with their values, its K-factor after the
    /// corner relief size and its name (the layout of the corpus's rule).
    #[test]
    fn a_rule_gives_its_expressions_and_k_factor() {
        let mut d = vec![0u8; 20];
        for (e, v) in [
            ("Thickness", 0.25),
            ("Thickness", 0.25),
            ("Thickness * 0.5", 0.125),
            ("Thickness * 2.0", 0.5),
        ] {
            d.extend(str16(e));
            d.extend(f64::to_le_bytes(v));
        }
        d.extend(str16("00000000-0000-0000-0000-000000000000"));
        d.extend([0, 0, 0, 0, 3, 0, 0, 0]);
        d.extend(str16("Thickness * 4.0"));
        d.extend(f64::to_le_bytes(1.0));
        d.extend([0; 4]);
        d.extend(f64::to_le_bytes(0.44));
        d.extend(str16("Steel"));
        d.extend(str16("Steel (mm)"));
        let r = rule(&d);
        assert_eq!(r.expressions.len(), 5, "{:?}", r.expressions);
        assert_eq!(r.expressions[2], ("Thickness * 0.5".to_owned(), 0.125));
        assert_eq!(r.k_factor, Some(0.44));
        assert_eq!(r.name.as_deref(), Some("Steel (mm)"));
        // The corner relief's shape before its size: trim to bend.
        assert_eq!(r.corner_shape, Some(3));
    }

    /// The bend relief's shape and width (mitcad#3848): the rule's layout
    /// in every design of the test sets: bend radius, gap, relief depth and
    /// remnant back to back, then the `u32` shape (0 straight, 1 tear, 2
    /// round) and the width, here the reference variant's 2 and 1.5
    /// thicknesses; straight is MitCad's rectangular relief. Without the
    /// shape there (another layout), neither is read.
    #[test]
    fn a_rule_gives_its_bend_relief_shape_and_width() {
        let with = |shape: u32| {
            let mut d = vec![0u8; 20];
            for (e, v) in [
                ("Thickness", 0.25),
                ("Thickness", 0.25),
                ("Thickness * 1.5", 0.375),
                ("Thickness * 2.0", 0.5),
            ] {
                d.extend(str16(e));
                d.extend(f64::to_le_bytes(v));
            }
            d.extend(shape.to_le_bytes());
            d.extend(str16("Thickness * 2"));
            d.extend(f64::to_le_bytes(0.5));
            d.extend(str16("00000000-0000-0000-0000-000000000000"));
            d.extend([0, 0, 0, 0, 3, 0, 0, 0]);
            d.extend(str16("Thickness * 4.0"));
            d.extend(f64::to_le_bytes(1.0));
            d.extend([0; 4]);
            d.extend(f64::to_le_bytes(0.44));
            d.extend(str16("Steel"));
            rule(&d)
        };
        let r = with(0);
        assert_eq!(r.bend_shape, Some(0));
        let k = r.relief_width.expect("the width is read");
        assert_eq!(r.expressions[k], ("Thickness * 2".to_owned(), 0.5));
        assert_eq!(
            r.expressions[RULE_RELIEF_DEPTH],
            ("Thickness * 1.5".to_owned(), 0.375)
        );
        assert_eq!(r.corner_shape, Some(3));
        assert_eq!(r.k_factor, Some(0.44));
        assert_eq!(with(1).bend_shape, Some(1));
        assert_eq!(with(2).bend_shape, Some(2));
        let other = with(9);
        assert_eq!((other.bend_shape, other.relief_width), (None, None));
        assert_eq!(bend_relief_type(0), Some("rectangular"));
        // The tear is the Tear bend relief, a slit (mitcad#4446).
        assert_eq!(bend_relief_type(1), Some("slit"));
        assert_eq!(bend_relief_type(2), None);
        assert_eq!(bend_shape_name(1), "tear");
        assert_eq!(bend_shape_name(2), "round");
        // The older test layout (a GUID text after the fourth expression)
        // has no width there.
        let mut d = vec![0u8; 20];
        for (e, v) in [
            ("Thickness", 0.25),
            ("Thickness", 0.25),
            ("Thickness * 0.5", 0.125),
            ("Thickness * 2.0", 0.5),
        ] {
            d.extend(str16(e));
            d.extend(f64::to_le_bytes(v));
        }
        d.extend(str16("00000000-0000-0000-0000-000000000000"));
        d.extend([0, 0, 0, 0, 3, 0, 0, 0]);
        d.extend(str16("Thickness * 4.0"));
        d.extend(f64::to_le_bytes(1.0));
        assert_eq!(rule(&d).relief_width, None);
    }

    /// The rule's corner relief shape (mitcad#3807), the `u32` after a
    /// `u32 0` before the size's text: round 0, square 1, tear 2, trim to
    /// bend 3 (the four corner variants of the reference models); round
    /// and square are MitCad's Corner Relief types. Other bytes there (a
    /// value's) give none.
    #[test]
    fn a_rule_gives_its_corner_relief_shape() {
        let with = |before: [u8; 8]| {
            let mut d = vec![0u8; 20];
            d.extend(str16("Thickness"));
            d.extend(f64::to_le_bytes(0.25));
            d.extend(before);
            d.extend(str16("Thickness * 4.0"));
            d.extend(f64::to_le_bytes(1.0));
            d.extend([0; 4]);
            d.extend(f64::to_le_bytes(0.44));
            d.extend(str16("Steel"));
            rule(&d).corner_shape
        };
        for shape in 0..4u8 {
            assert_eq!(with([0, 0, 0, 0, shape, 0, 0, 0]), Some(u32::from(shape)));
        }
        assert_eq!(with([0, 0, 0, 0, 7, 0, 0, 0]), None);
        assert_eq!(with(f64::to_le_bytes(0.2)), None);
        assert_eq!(corner_relief_type(0), Some("round"));
        assert_eq!(corner_relief_type(1), Some("rectangular"));
        assert_eq!(corner_relief_type(2), None);
        assert_eq!(corner_relief_type(3), None);
        assert_eq!(corner_shape_name(1), "square");
        assert_eq!(corner_shape_name(3), "trim_to_bend");
    }

    /// A rule of record version 330 (mitcad#4241, mitcad#4267, GitHub #1473):
    /// after the relief width's value a `u32` (6 there) and the corner
    /// shape, no GUID text; the K-factor right after the corner relief
    /// size's value, the material's name after it.
    #[test]
    fn a_rule_of_version_330_gives_its_k_factor_and_corner_shape() {
        let mut d = vec![0u8; 20];
        for (e, v) in [
            ("Thickness", 0.1),
            ("Thickness", 0.1),
            ("Thickness * 0.5", 0.05),
            ("Thickness * 2.0", 0.2),
        ] {
            d.extend(str16(e));
            d.extend(f64::to_le_bytes(v));
        }
        d.extend(0u32.to_le_bytes());
        d.extend(str16("Thickness"));
        d.extend(f64::to_le_bytes(0.1));
        d.extend([6, 0, 0, 0, 3, 0, 0, 0]);
        d.extend(str16("Thickness * 4.0"));
        d.extend(f64::to_le_bytes(0.4));
        d.extend(f64::to_le_bytes(0.44));
        let material = d.len();
        d.extend(str16("Steel"));
        let material_end = d.len();
        d.extend(str16("Thickness"));
        d.extend(f64::to_le_bytes(0.1));
        d.extend(str16("Steel1 (mm)"));
        let r = rule(&d);
        assert_eq!(r.k_factor, Some(0.44));
        assert_eq!(r.corner_shape, Some(3));
        assert_eq!(r.bend_shape, Some(0));
        assert_eq!(r.relief_width, Some(4));
        assert_eq!(r.name.as_deref(), Some("Steel1 (mm)"));
        // The preceding f64 is accepted only with the material name after it.
        d[material..material_end].fill(0xff);
        assert_eq!(rule(&d).k_factor, None);
    }

    /// An edge flange's inside radius (mitcad#4267): at `p + 37` in the
    /// layout seen before; at `p + 28` (after the side byte and a zero byte)
    /// in GitHub #1473's, where `p + 37` holds a reference's bytes.
    #[test]
    fn an_edge_flange_gives_its_radius_in_either_layout() {
        let p = 10;
        let mut old = vec![0u8; p + 60];
        old[p + 37..p + 45].copy_from_slice(&0.2f64.to_le_bytes());
        assert_eq!(flange_radius(&old, p), Some(0.2));
        let mut new = vec![0u8; p + 60];
        new[p + 26] = 1;
        new[p + 28..p + 36].copy_from_slice(&0.1f64.to_le_bytes());
        new[p + 37..p + 48].copy_from_slice(&mark(0x0d5e));
        assert_eq!(flange_radius(&new, p), Some(0.1));
        assert_eq!(flange_radius(&[0u8; 80], p), None);
    }

    /// An edge flange's miter option (mitcad#3807): the byte before the
    /// list header `1, 1, edges, 3`, 80 bytes before the bend position
    /// with two edges (the reference models' layout); 0 without the
    /// option; none without the header.
    #[test]
    fn an_edge_flange_gives_its_miter_option() {
        let section = |miter: u8, edges: u32| {
            let mut d = vec![0u8; 30];
            d.push(miter);
            for v in [1u32, 1, edges, 3, 0] {
                d.extend(v.to_le_bytes());
            }
            d.extend(0x131u64.to_le_bytes());
            d.extend(6u64.to_le_bytes());
            d.extend(0x132u64.to_le_bytes());
            d.resize(30 + 80, 0);
            let q = d.len();
            d.extend(2u32.to_le_bytes());
            (d, q)
        };
        let (d, q) = section(1, 2);
        assert_eq!(q - 30, 80);
        assert_eq!(flange_miter(&d, q, 2), Some(true));
        let (d, q) = section(0, 2);
        assert_eq!(flange_miter(&d, q, 2), Some(false));
        // Another edge count's header is not this flange's.
        assert_eq!(flange_miter(&d, q, 1), None);
    }

    /// A rule whose writer keeps the K-factor in an unfold rule of its own
    /// (mitcad#2117): the material's name follows the corner relief size's
    /// value and its four zero bytes, so the rule gives no K-factor (the
    /// name's bytes read as one were 1.8e-306); the unfold rule's record
    /// gives it after its root part, or by its name.
    #[test]
    fn a_rule_without_its_k_factor_and_its_unfold_rule() {
        let mut d = vec![0u8; 20];
        for (e, v) in [("Thickness", 0.2), ("Thickness * 4.0", 0.8)] {
            d.extend(str16(e));
            d.extend(f64::to_le_bytes(v));
        }
        d.extend([0; 4]);
        d.extend(str16("Steel"));
        d.extend(str16("Thickness"));
        d.extend(f64::to_le_bytes(0.2));
        d.extend(str16("Steel (mm)"));
        let r = rule(&d);
        assert_eq!(r.k_factor, None, "{:?}", r.k_factor);
        assert_eq!(r.name.as_deref(), Some("Steel (mm)"));
        // The unfold rule: its K-factor right after the root part.
        let mut u = vec![0u8; 21];
        u.extend(f64::to_le_bytes(0.44));
        u.extend(str16("00000000-0000-0000-0000-000000000000"));
        u.extend([0; 4]);
        u.extend(str16("Linear (k=0.44)"));
        assert_eq!(unfold_rule_k(&u, 21), Some(0.44));
        // Without it there, by its name; with neither, none.
        let mut named = vec![0u8; 29];
        named.extend(str16("Linear (k=0.38)"));
        assert_eq!(unfold_rule_k(&named, 21), Some(0.38));
        assert_eq!(unfold_rule_k(&[0u8; 40], 21), None);
    }

    /// A K-factor that is not read takes the Sheet Rules default 0.44
    /// (mitcad#4241) and is named as inferred; a read one is kept as it is.
    #[test]
    fn an_unread_k_factor_takes_the_sheet_rules_default() {
        let mut inferred = Vec::new();
        assert_eq!(k_factor_json(None, &mut inferred), json!({"value": 0.44}));
        assert_eq!(
            inferred,
            ["k_factor: not read; the Sheet Rules default 0.44 is taken"]
        );
        let mut inferred = Vec::new();
        assert_eq!(
            k_factor_json(Some(0.38), &mut inferred),
            json!({"value": 0.38})
        );
        assert!(inferred.is_empty(), "{inferred:?}");
    }

    /// A marked reference (flag, id, two zero bytes).
    fn mark(id: u64) -> Vec<u8> {
        let mut b = vec![1];
        b.extend(id.to_le_bytes());
        b.extend([0, 0]);
        b
    }

    /// A hem record's fixed section (the corpus's layout) after `skip`
    /// bytes: bend position, edge count 1, wrapper and settings, the
    /// retained fields, the owners at their section offsets, the form at
    /// `tail`, a byte, the rule's radius and a result count.
    fn hem_record(skip: usize, owners: &[(usize, u64)], tail: usize, form: u32) -> Vec<u8> {
        let mut d = vec![0u8; skip];
        d.extend(4u32.to_le_bytes());
        d.extend(1u32.to_le_bytes());
        d.extend(mark(0x13f));
        d.extend(mark(0x14f));
        d.extend(1u32.to_le_bytes());
        d.extend([0, 0]);
        d.extend(4u32.to_le_bytes());
        d.resize(skip + tail, 0);
        for &(at, o) in owners {
            d[skip + at..skip + at + 11].copy_from_slice(&mark(o));
        }
        d.extend(form.to_le_bytes());
        d.push(0);
        d.extend(0.25f64.to_le_bytes());
        d.extend([0; 6]);
        d.extend(2u32.to_le_bytes());
        d.extend(mark(0x174));
        d.extend(vec![0u8; 40]);
        d
    }

    /// The marked references of a synthetic record whose ids are known.
    fn reader(d: &[u8], known: &[u64]) -> impl Fn(usize) -> Option<u64> {
        let d = d.to_vec();
        let known = known.to_vec();
        move |p: usize| {
            let b = d.get(p..p + 11)?;
            let id = u64::from_le_bytes(b[1..9].try_into().ok()?);
            (b[0] == 1 && b[9..] == [0, 0] && known.contains(&id)).then_some(id)
        }
    }

    /// An open hem's section (two owners, header shift 4) gives its form,
    /// bend position and the rule's radius; a teardrop's (three owners)
    /// its form further on; owners not in the section find none.
    #[test]
    fn a_hem_section_gives_its_form_position_and_radius() {
        let known = [0x13a, 0x13d, 0x140, 0x13f, 0x14f, 0x174];
        let d = hem_record(89, &[(42, 0x13a), (53, 0x13d)], 66, 1);
        let at = reader(&d, &known);
        let s = hem_section(&d, &at, &[0x13a, 0x13d]).expect("found");
        assert_eq!(
            s,
            HemSection {
                position: 4,
                form: 1,
                rule_radius: 0.25,
                flip: false,
            }
        );
        // The Flip byte of the common controls (mitcad#4378).
        let mut flipped = d.clone();
        flipped[89 + 40] = 1;
        let s = hem_section(&flipped, &reader(&flipped, &known), &[0x13a, 0x13d]).expect("found");
        assert!(s.flip);
        flipped[89 + 40] = 7;
        assert!(hem_section(&flipped, &reader(&flipped, &known), &[0x13a, 0x13d]).is_err());
        assert_eq!(hem_form(s.form), Some("open"));
        assert_eq!(hem_roles("open"), ["HemGap", "HemLength"]);
        // A rolled hem's owners start a byte earlier, 13 bytes apart.
        let d = hem_record(85, &[(41, 0x13a), (54, 0x13d)], 66, 2);
        let at = reader(&d, &known);
        let s = hem_section(&d, &at, &[0x13a, 0x13d]).expect("found");
        assert_eq!(hem_form(s.form), Some("rolled"));
        let d = hem_record(89, &[(42, 0x13d), (53, 0x13a), (64, 0x140)], 76, 4);
        let at = reader(&d, &known);
        let s = hem_section(&d, &at, &[0x13a, 0x13d, 0x140]).expect("found");
        assert_eq!(hem_form(s.form), Some("teardrop"));
        assert_eq!(s.rule_radius, 0.25);
        assert!(hem_section(&d, &at, &[0x13a, 0x999]).is_err());
        assert!(hem_section(&d, &at, &[0x13a]).is_err());
    }

    /// An edge wrapper's counted references (mitcad#4378): the reference
    /// models' one (the main group only; its root part ending at 21), and
    /// the description's five (main group, two boundary groups, two offset
    /// owners), a null one a zero byte; a frame of no main group or of a
    /// byte that is no reference is none.
    #[test]
    fn an_edge_wrapper_gives_its_groups_and_offset_owners() {
        let known = [0x13d, 0x151, 0x160, 0x161];
        let frame = |count: u32, refs: &[Option<u64>]| {
            let mut d = vec![0u8; 24];
            d.extend(count.to_le_bytes());
            d.extend(0u32.to_le_bytes());
            for r in refs {
                match r {
                    Some(id) => d.extend(mark(*id)),
                    None => d.push(0),
                }
            }
            d.extend([0, 0]);
            d.extend(mark(0x13d));
            d
        };
        let members = |d: &[u8]| {
            let r = reader(d, &known);
            wrapper_members(d, 21, &|p| r(p).map(|id| (id, p + 11)))
        };
        assert_eq!(members(&frame(1, &[Some(0x13d)])), Some(vec![Some(0x13d)]));
        let five = [Some(0x13d), None, Some(0x151), Some(0x160), Some(0x161)];
        assert_eq!(members(&frame(5, &five)), Some(five.to_vec()));
        assert_eq!(members(&frame(1, &[None])), None);
        let mut bad = frame(1, &[Some(0x13d)]);
        bad[32] = 7;
        assert_eq!(members(&bad), None);
        let mut shifted = frame(1, &[Some(0x13d)]);
        shifted[22] = 1;
        assert_eq!(members(&shifted), None);
    }

    /// A hem's form (mitcad#4378): the stored code where the parameters
    /// are its form's (each of the six reference hems: open 1 and flat 6
    /// with gap and length, rolled 2 with angle and radius, double 3 with
    /// gap, length and setback, teardrop 4 and rope 5 with gap, length and
    /// radius); the parameters' form where the code contradicts them or is
    /// unknown, both where they leave two; parameters of no form refused.
    #[test]
    fn a_hem_s_form_is_its_code_where_its_parameters_agree() {
        let gap_length = ["HemGap", "HemLength"];
        let angle_radius = ["HemAngle", "HemRadius"];
        let three = ["HemGap", "HemLength", "HemRadius"];
        let double = ["HemGap", "HemLength", "HemSetback"];
        for (code, roles, form) in [
            (1, &gap_length[..], "open"),
            (6, &gap_length[..], "flat"),
            (2, &angle_radius[..], "rolled"),
            (3, &double[..], "double"),
            (4, &three[..], "teardrop"),
            (5, &three[..], "rope"),
        ] {
            assert_eq!(hem_form_of(code, roles), Ok((vec![form], None)), "{form}");
        }
        // A code that contradicts its parameters: the parameters' one form.
        let (forms, note) = hem_form_of(1, &angle_radius).expect("a form");
        assert_eq!(forms, ["rolled"]);
        assert!(
            note.expect("a note")
                .contains("not the form of its parameters")
        );
        // An unknown code with gap and length: open or flat, for the
        // replay to tell.
        let (forms, note) = hem_form_of(0, &gap_length).expect("forms");
        assert_eq!(forms, ["open", "flat"]);
        assert!(note.expect("a note").contains("open or flat"));
        assert_eq!(hem_form_of(9, &double).expect("a form").0, ["double"]);
        assert!(hem_form_of(1, &["HemGap"]).is_err());
    }

    /// An Unfold's slots (mitcad#2117): the first face slot holds the
    /// bends' faces, the second the one stationary face, the body slots
    /// the body (each once); other layouts are refused.
    #[test]
    fn an_unfolds_slots_give_its_bends_stationary_face_and_body() {
        let slots = vec![
            (16, vec![11, 12, 13, 14]),
            (16, vec![21]),
            (4, vec![31]),
            (8, vec![31]),
        ];
        assert_eq!(
            unfold_slots(&slots),
            Ok(UnfoldSlots {
                bends: vec![11, 12, 13, 14],
                stationary: 21,
                bodies: vec![31],
            })
        );
        // Two stationary faces, a slot missing, no bend.
        assert!(unfold_slots(&[(16, vec![11]), (16, vec![21, 22])]).is_err());
        assert!(unfold_slots(&[(16, vec![11]), (4, vec![31])]).is_err());
        assert!(unfold_slots(&[(16, vec![]), (16, vec![21])]).is_err());
        // A Refold's body slot.
        assert_eq!(unfold_bodies(&[(8, vec![31])]), [31]);
        assert!(unfold_bodies(&[(16, vec![11])]).is_empty());
    }
}
