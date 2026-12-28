// SPDX-License-Identifier: MIT
//! The middle of a free stretch of a side (mitcad#1401; `reference/build.md`,
//! "BUILD: profile assemblies", *Middle of Gap*): the profiles standing on
//! a side's slot, and those that touch the side there without standing on
//! it (`touching.rs`, mitcad#7303), split it into free stretches, each from
//! the far face of the profile towards end A (or end A) to the near face of
//! the one towards end B (or end B). A part placed from the middle of one
//! (`at.from` `gap`) is centred between them: its joint's slide is an
//! expression of their slides (and of the side's length at an end), so
//! that it stays centred when either moves or the side's length changes.
//! When one of them goes, the model binds it to the side's nearer end in
//! place (`mitcad_model::build`, `gap.rs`).

use std::collections::BTreeSet;

use mitcad_model::features::{FeatureDef, GeomRef, JointDef, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::JointKind;
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::{ParamId, Parameters};
use mitcad_model::{Document, ModelError};

use crate::BuildRole;
use crate::place::{EditCrateOps, Target, reach_along, refuse};
use crate::prelude::*;

/// Where a profile's face is along a side, from end A: now (`at`), and as
/// what keeps it there, the design's parameters each times a factor and
/// `plus` (a face 15 before a slide `d14`: `d14` once, -15).
#[derive(Debug, Clone, PartialEq)]
pub struct Boundary {
    pub at: f64,
    pub terms: Vec<(String, f64)>,
    pub plus: f64,
}

/// A profile that takes its part of a side: one standing on its slot (its
/// faces follow its joint's slide), or one that touches the side there
/// (`touching.rs`).
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    pub component: ComponentUid,
    pub near: Boundary,
    pub far: Boundary,
}

/// A free stretch of a side, as distances from its end A: from the far
/// face of the profile `a` (end A when None) to the near face of `b` (end
/// B when None).
#[derive(Debug, Clone, PartialEq)]
pub struct SideGap {
    pub start: f64,
    pub end: f64,
    pub a: Option<Standing>,
    pub b: Option<Standing>,
}

impl SideGap {
    pub fn middle(&self) -> f64 {
        (self.start + self.end) / 2.0
    }

    /// Whether a profile bounds it: the whole free side is the side's
    /// middle, not a stretch between profiles.
    pub fn between(&self) -> bool {
        self.a.is_some() || self.b.is_some()
    }

    /// Whether a part `width` wide fits in it.
    pub fn takes(&self, width: f64) -> bool {
        self.end - self.start >= width - 1e-9
    }

    /// The profiles it lies between, as the part's record keeps them.
    pub fn neighbours(&self) -> [Option<ComponentUid>; 2] {
        [
            self.a.as_ref().map(|s| s.component),
            self.b.as_ref().map(|s| s.component),
        ]
    }
}

/// Whether the parameter `id` uses `on`, directly or through others.
fn depends_on(params: &Parameters, id: ParamId, on: ParamId) -> bool {
    let mut stack = vec![id];
    let mut seen = BTreeSet::new();
    while let Some(p) = stack.pop() {
        if p == on {
            return true;
        }
        if seen.insert(p)
            && let Some(param) = params.get(p)
        {
            stack.extend(param.dependencies().iter().copied());
        }
    }
    false
}

/// The parameter a BUILD part's joint slides by.
pub(crate) fn slide_param<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
) -> Option<ParamId> {
    let joint = doc.part_info(component)?.record.joint?;
    let FeatureDef::Joint(j) = &doc.feature(joint)?.def else {
        return None;
    };
    j.position.get(&j.slide_axis.motion()).copied()
}

/// The profiles standing on the slot `slot` of the derived part `part` at
/// `path` (their joints slide on it), but `except`; and none whose slide
/// uses `except`'s, which would make a cycle. On a side's middle between
/// its slots also those on the side's slots, and on a slot those centred
/// on its side (mitcad#2002): they are in each other's way.
pub(crate) fn standing_on<K: Kernel>(
    doc: &Document<K>,
    path: &[OccurrenceUid],
    part: FeatureUid,
    slot: &str,
    except: Option<ComponentUid>,
) -> Vec<Standing> {
    let avoid = except.and_then(|c| slide_param(doc, c));
    let mut out = Vec::new();
    for c in &doc.assembly().components {
        let Some(record) = &c.build else {
            continue;
        };
        if record.role != BuildRole::Profile || Some(c.uid) == except {
            continue;
        }
        let Some(joint) = record.joint else {
            continue;
        };
        let Some(FeatureDef::Joint(j)) = doc.feature(joint).map(|e| &e.def) else {
            continue;
        };
        let on_slot = match &j.b.geometry {
            GeomRef::Mount { feature, name } => *feature == part && crate::same_lane(name, slot),
            _ => false,
        };
        if j.kind != JointKind::Slider || j.b.occurrence.0.as_slice() != path || !on_slot {
            continue;
        }
        let Some(&id) = j.position.get(&j.slide_axis.motion()) else {
            continue;
        };
        let Some(at) = doc.parameters().value(id) else {
            continue;
        };
        if avoid.is_some_and(|a| depends_on(doc.parameters(), id, a)) {
            continue;
        }
        let Some(info) = doc.part_info(c.uid) else {
            continue;
        };
        let reach = doc.side_reach(&info, joint, None);
        let slide = doc.parameters().name(id);
        let face = |by: f64| Boundary {
            at: at + by,
            terms: vec![(slide.clone(), 1.0)],
            plus: by,
        };
        out.push(Standing {
            component: c.uid,
            near: face(reach.0),
            far: face(reach.1),
        });
    }
    out
}

/// The free stretches of a side `length` long that the profiles
/// `standing` leave, from end A; the whole side when none is on it.
pub(crate) fn gaps_along(standing: &[Standing], length: f64) -> Vec<SideGap> {
    let mut sorted = standing.to_vec();
    sorted.sort_by(|p, q| p.near.at.total_cmp(&q.near.at));
    let mut out = Vec::new();
    let mut start = 0.0;
    let mut a: Option<Standing> = None;
    for s in sorted {
        let end = s.near.at.min(length);
        if end > start + 1e-9 {
            out.push(SideGap {
                start,
                end,
                a: a.clone(),
                b: Some(s.clone()),
            });
        }
        if s.far.at >= start {
            start = s.far.at;
            a = Some(s);
        }
    }
    if length > start + 1e-9 {
        out.push(SideGap {
            start,
            end: length,
            a,
            b: None,
        });
    }
    out
}

/// The free stretch a point along the side (from end A) is in.
pub(crate) fn gap_containing(gaps: &[SideGap], at: f64) -> Option<&SideGap> {
    gaps.iter()
        .find(|g| g.start - 1e-9 <= at && at <= g.end + 1e-9)
}

/// Adds `by` times the parameter `name` to a sum.
fn add_term(terms: &mut Vec<(String, f64)>, name: &str, by: f64) {
    match terms.iter_mut().find(|(n, _)| n == name) {
        Some((_, k)) => *k += by,
        None => terms.push((name.to_owned(), by)),
    }
}

/// A sum of parameters as an expression: `d14 + d20`, `d3 - d20`,
/// `2 * d3`.
fn sum_text(terms: &[(String, f64)]) -> String {
    let mut out = String::new();
    for (name, k) in terms {
        out.push_str(match (out.is_empty(), *k < 0.0) {
            (true, false) => "",
            (true, true) => "-",
            (false, false) => " + ",
            (false, true) => " - ",
        });
        if k.abs() != 1.0 {
            out.push_str(&format!("{} * ", k.abs()));
        }
        out.push_str(name);
    }
    out
}

/// ` + k` or ` - k` after an expression, to a millionth of a millimetre (a
/// quarter of an inch size has more than three decimals); nothing for 0.
fn plus(k: f64) -> String {
    let text = format!("{:.6}", k.abs());
    match (text.trim_end_matches('0').trim_end_matches('.'), k > 0.0) {
        ("0", _) => String::new(),
        (text, true) => format!(" + {text}"),
        (text, false) => format!(" - {text}"),
    }
}

/// The slide of a part centred in `gap`, `offset` from its middle (towards
/// end B), as the joint keeps it: the middle of the bounding faces, an
/// expression of what keeps the two (the slides of profiles standing on
/// the slot), end B the side's length `length` (between 30 profiles
/// `(d14 + d20) / 2`, `d20 / 2 - 7.5` from end A, `d20 / 2 + 7.5` from a 30
/// member across end A, `(d14 + d3) / 2 + 7.5` to end B); a number when
/// nothing moves either. `middle` is the part's middle from its slide.
pub(crate) fn gap_slide_value(
    gap: &SideGap,
    offset: &ValueInput,
    middle: f64,
    length: Option<&str>,
) -> Result<ValueInput, ModelError> {
    let mut terms = Vec::new();
    let mut k = -middle;
    for face in [
        gap.a.as_ref().map(|a| &a.far),
        gap.b.as_ref().map(|b| &b.near),
    ]
    .into_iter()
    .flatten()
    {
        for (name, by) in &face.terms {
            add_term(&mut terms, name, *by);
        }
        k += face.plus / 2.0;
    }
    if gap.b.is_none() {
        let length = length
            .ok_or_else(|| refuse("the part has no length to find the free stretch's end"))?;
        add_term(&mut terms, length, 1.0);
    }
    // Two that move alike the other way round leave the middle still.
    terms.retain(|(_, by)| by.abs() > 1e-9);
    let half = match terms.as_slice() {
        [] => None,
        [(one, by)] if *by == 1.0 => Some(format!("{one} / 2")),
        _ => Some(format!("({}) / 2", sum_text(&terms))),
    };
    Ok(match (half, offset) {
        (Some(half), ValueInput::Number(n)) => ValueInput::Name(format!("{half}{}", plus(k + n))),
        (Some(half), ValueInput::Name(text)) => {
            ValueInput::Name(format!("{half} + ({text}){}", plus(k)))
        }
        (None, ValueInput::Number(n)) => ValueInput::Number(k + n),
        (None, ValueInput::Name(text)) => ValueInput::Name(format!("({text}){}", plus(k))),
    })
}

/// Everything that takes its part of the side `slot` of `target` from a
/// part reaching `across` it (`touching.rs`): the profiles `standing` on
/// the slot, and those that touch the side there.
pub(crate) fn with_touching<K: Kernel>(
    doc: &Document<K>,
    standing: &[Standing],
    target: &Target,
    slot: &str,
    across: Option<(f64, f64)>,
    except: Option<ComponentUid>,
) -> Vec<Standing> {
    let mut all = standing.to_vec();
    for t in crate::touching::touching(doc, target, slot, across, except) {
        if all.iter().all(|s| s.component != t.component) {
            all.push(t);
        }
    }
    all
}

/// How far a placed part reaches across the slot its joint `j` is on, at
/// the rotation `rotate` (else its joint's).
fn reach_across<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    j: &JointDef,
    rotate: Option<f64>,
) -> Option<(f64, f64)> {
    let GeomRef::Mount { name: own, .. } = &j.a.geometry else {
        return None;
    };
    let mut own = *doc.part_info(component)?.mount(own)?;
    if let Some(o) = &j.a.frame_override {
        own = mitcad_model::internal::joints::apply_override(&own, o).ok()?;
    }
    let angle = rotate
        .or_else(|| j.angle.and_then(|id| doc.parameters().value(id)))
        .unwrap_or(0.0);
    let bounds = doc.part_bounds(component)?;
    Some(reach_along(Some(&bounds), &own, angle, j.flip, 1))
}

/// The free stretch a placed part stands in (`centre` along the slot of
/// its joint `j`, from end A of a side `length` long), between the other
/// profiles on that slot and those touching the side there: for an edit to
/// Middle of Gap (turned to `rotate` by the same edit) and for its offset.
pub(crate) fn gap_of_part<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    name: &str,
    j: &JointDef,
    centre: f64,
    length: Option<f64>,
    rotate: Option<f64>,
) -> Result<SideGap, ModelError> {
    let GeomRef::Mount {
        feature,
        name: slot,
    } = &j.b.geometry
    else {
        return Err(refuse(format!(
            "{name} is not on a profile's side: Middle of Gap needs one"
        )));
    };
    let length = length.ok_or_else(|| refuse(format!("the profile {name} is on has no length")))?;
    let mut standing = standing_on(doc, &j.b.occurrence.0, *feature, slot, Some(component));
    if let Some(target) = doc
        .target(&j.b.occurrence.0)
        .filter(|t| t.info.part == Some(*feature))
    {
        let across = reach_across(doc, component, j, rotate);
        standing = with_touching(doc, &standing, &target, slot, across, Some(component));
    }
    gap_containing(&gaps_along(&standing, length), centre)
        .cloned()
        .ok_or_else(|| refuse(format!("{name} stands in no free stretch between profiles")))
}
