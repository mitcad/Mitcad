// SPDX-License-Identifier: MIT
//! Panel joints (mitcad#2604, step 2; `reference/build.md`, *Panel joints*):
//! `build_panel_joint` joins two BUILD parts where a panel's edge meets
//! the other part's face. The other part loses a dado, a rabbet or a
//! groove, kept in its derived part's `cuts` as the timber joinery's
//! housings are; the panel's size grows by the joint's depth, as Panel
//! sizes a sheet into a frame's slots, so that the part in the joint is
//! part of its size (a tongue too: the panel grows by the depth and loses
//! the shoulders beside the tongue). The panel moves so that only its edge
//! in the joint moves; its other edges stay where they were.

use serde::Deserialize;

use crate::geometry::{V3, cross, dot, inverse, scale, unit};
use crate::parts::as_input;
use crate::place::{SourceUse, edit_bound, edit_joint, edit_part, refuse};
use crate::prelude::*;
use crate::wood::Member;
use crate::{BuildRole, connect::evaluated};
use mitcad_model::datum::OriginDatum;
use mitcad_model::expr::Unit;
use mitcad_model::features::derived_part::PartCut;
use mitcad_model::features::wood_joint::DEFAULT_CLEARANCE;
use mitcad_model::features::{FeatureDef, GeomRef, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::internal::build::{part_option_values, round, value_in};
use mitcad_model::joints::JointKind;
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::ParamId;
use mitcad_model::part_options::PartValue;
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, ModelError};

/// How near the panel's edge must lie to the other part's face, and its
/// faces to the other part's edges for an open end, mm (the import's
/// geometric tolerance, mitcad#224).
pub const MEETS: f64 = 0.01;

/// How far a cut runs on past the other part's material where it is open,
/// mm.
const PAST: f64 = 1.0;

/// The kind of a panel joint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelJointKind {
    /// The panel's whole edge in a housing across the other part.
    Dado,
    /// The same at the other part's edge, where the housing is open.
    Rabbet,
    /// A tongue along the panel's edge in a groove.
    TongueAndGroove,
}

impl PanelJointKind {
    /// The kind's name in commands and answers.
    pub fn as_str(self) -> &'static str {
        match self {
            PanelJointKind::Dado => "dado",
            PanelJointKind::Rabbet => "rabbet",
            PanelJointKind::TongueAndGroove => "tongue_and_groove",
        }
    }

    /// The other part's cut, as its derived part keeps it.
    fn cut_kind(self) -> &'static str {
        match self {
            PanelJointKind::Dado => "dado",
            PanelJointKind::Rabbet => "rabbet",
            PanelJointKind::TongueAndGroove => "groove",
        }
    }

    /// The undo step's words, one whole label per kind so that no English
    /// word is a parameter of a translated template (mitcad#4616).
    fn label(self) -> &'static str {
        match self {
            PanelJointKind::Dado => "Wood Joint Dado",
            PanelJointKind::Rabbet => "Wood Joint Rabbet",
            PanelJointKind::TongueAndGroove => "Wood Joint Tongue and Groove",
        }
    }
}

/// `build_panel_joint`'s fields.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelJointInput {
    /// The panel whose edge goes into the joint (uid or name).
    pub panel: String,
    /// The part it goes into (uid or name).
    pub into: String,
    pub kind: PanelJointKind,
    pub depth: ValueInput,
    /// A tongue's thickness.
    #[serde(default)]
    pub thickness: Option<ValueInput>,
    /// A tongue's middle from the panel's middle, across it.
    #[serde(default)]
    pub offset_thickness: Option<ValueInput>,
    /// The gap on each side of what goes into the cut (default 0.1 mm).
    #[serde(default)]
    pub clearance: Option<ValueInput>,
}

/// How the panel's size grows: its value in its derived part, or the
/// overlap of the bound length that sets it.
#[derive(Debug, Clone)]
pub enum Growth {
    Value(ValueInput),
    Bound(FeatureUid),
}

/// A panel joint planned against the parts as they are.
#[derive(Debug, Clone)]
pub struct PanelJointPlan {
    pub kind: PanelJointKind,
    pub panel: ComponentUid,
    pub into: ComponentUid,
    pub panel_part: FeatureUid,
    pub into_part: FeatureUid,
    /// The panel's parameter that grows (its width or height) and its new
    /// value.
    pub parameter: String,
    pub size: f64,
    pub depth: f64,
    pub growth: Growth,
    /// The joint that holds the panel and its new shift.
    pub joint: FeatureUid,
    pub shift: V3,
    /// The other part's new cut, and the panel's cuts after the joint (its
    /// earlier ones moved with it, then the tongue's shoulders).
    pub cut: PartCut<ValueInput>,
    pub panel_cuts: Vec<PartCut<ValueInput>>,
    pub shoulders: usize,
}

/// The document's BUILD methods of this block, as an extension trait
/// (mitcad#777): BUILD planning lives in a crate above the model.
pub trait PanelJointBuild<K: Kernel> {
    /// What `build_panel_joint` would do, or why it refuses, in words.
    fn plan_panel_joint(&self, input: &PanelJointInput) -> Result<PanelJointPlan, ModelError>;

    /// `build_panel_joint`: the other part cut and the panel grown, one
    /// undo step.
    fn build_panel_joint(&mut self, input: &PanelJointInput) -> Result<PanelJointPlan, ModelError>;
}

/// A number rounded to a micrometre's millionth, -0 as 0.
fn tidy(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

/// A value plus a number, as a value: a number stays one, an expression
/// gets the number added.
fn plus(value: &ValueInput, add: f64) -> ValueInput {
    match value {
        ValueInput::Number(n) => ValueInput::Number(tidy(n + add)),
        ValueInput::Name(e) if add >= 0.0 => {
            ValueInput::Name(format!("{e} + {}", round(tidy(add))))
        }
        ValueInput::Name(e) => ValueInput::Name(format!("{e} - {}", round(tidy(-add)))),
    }
}

/// The overlap of two ranges.
fn overlap(p: (f64, f64), q: (f64, f64)) -> f64 {
    p.1.min(q.1) - p.0.max(q.0)
}

/// A range of a cut across what goes into it, `lo` to `hi` grown by the
/// clearance, run on past the other part's material where it reaches
/// within the tolerance of its edge (an open end).
fn across(lo: f64, hi: f64, clearance: f64, other: (f64, f64)) -> [f64; 2] {
    let mut r = [lo - clearance, hi + clearance];
    if r[0] <= other.0 + MEETS {
        r[0] = r[0].min(other.0 - PAST);
    }
    if r[1] >= other.1 - MEETS {
        r[1] = r[1].max(other.1 + PAST);
    }
    r
}

/// A box in the host (from `ranges[i][0]` to `ranges[i][1]` along
/// `axes[i]`, the third axis given either way) as a cut of a part placed at
/// `placement`.
fn cut_of(
    placement: &Transform,
    kind: &str,
    with: ComponentUid,
    axes: [V3; 3],
    ranges: [[f64; 2]; 3],
    depth: f64,
) -> PartCut<ValueInput> {
    let [e1, e2, e3] = axes;
    let mut ranges = ranges;
    let c = cross(e1, e2);
    if dot(c, e3) < 0.0 {
        ranges[2] = [-ranges[2][1], -ranges[2][0]];
    }
    let corner = (0..3).fold([0.0; 3], |acc, k| {
        crate::geometry::add(acc, scale([e1, e2, c][k], ranges[k][0]))
    });
    let to_local = inverse(placement);
    let origin = to_local.apply_point(corner);
    let x = to_local.apply_vector(e1);
    let y = to_local.apply_vector(e2);
    PartCut {
        kind: kind.to_owned(),
        with: Some(with),
        junction: None,
        origin: origin.map(|v| ValueInput::Number(tidy(v))),
        x: x.map(tidy),
        y: y.map(tidy),
        size: ranges.map(|r| ValueInput::Number(tidy(r[1] - r[0]))),
        depth: Some(tidy(depth)),
    }
}

/// Where the panel's edge meets the other part: the panel's local axis
/// along which it grows (0: x, its width; 1: y, its height), which way
/// (+1 or -1), and in the host the direction into the other part, the
/// edge's length and the panel's thickness.
struct Meeting {
    axis: usize,
    sign: f64,
    n: V3,
    u: V3,
    v: V3,
    /// The edge's plane along `n`.
    at: f64,
}

/// The panel's edge that lies on the other part's face, or `inside` it by a
/// joint's depth, with the parts overlapping across it.
fn meeting(a: &Member, b: &Member, inside: f64) -> Option<Meeting> {
    let local = |i: usize| {
        let mut e = [0.0; 3];
        e[i] = 1.0;
        a.placement.apply_vector(e)
    };
    for axis in 0..2 {
        for sign in [1.0, -1.0] {
            let n = unit(scale(local(axis), sign))?;
            let (_, at) = a.extent(n);
            let (b_lo, _) = b.extent(n);
            if (at - inside - b_lo).abs() > MEETS {
                continue;
            }
            let u = local(1 - axis);
            let v = local(2);
            if overlap(a.extent(u), b.extent(u)) > MEETS
                && overlap(a.extent(v), b.extent(v)) > MEETS
            {
                return Some(Meeting {
                    axis,
                    sign,
                    n,
                    u,
                    v,
                    at,
                });
            }
        }
    }
    None
}

impl<K: Kernel> PanelJointBuild<K> for Document<K> {
    fn plan_panel_joint(&self, input: &PanelJointInput) -> Result<PanelJointPlan, ModelError> {
        let panel = self.component_by_ref(&input.panel)?;
        let into = self.component_by_ref(&input.into)?;
        if panel == into {
            return Err(refuse("the joint needs two different parts"));
        }
        let a = self
            .member(panel)
            .ok_or_else(|| refuse("the part with the edge must be a placed BUILD panel"))?;
        let b = self
            .member(into)
            .ok_or_else(|| refuse("the other part must be a placed BUILD part"))?;
        if a.info.meta.role != BuildRole::Panel {
            return Err(refuse("the part with the edge must be a panel"));
        }
        let panel_part = a
            .info
            .part
            .ok_or_else(|| refuse("the panel is not made from a library part"))?;
        let into_part = b
            .info
            .part
            .ok_or_else(|| refuse("the other part is not made from a library part"))?;
        // The sizes.
        let depth = value_in(self, &input.depth, Unit::MM)?;
        if depth.is_nan() || depth <= 0.0 {
            return Err(refuse("the joint's depth must be greater than zero"));
        }
        let clearance = match &input.clearance {
            Some(v) => value_in(self, v, Unit::MM)?,
            None => DEFAULT_CLEARANCE,
        };
        if clearance.is_nan() || clearance < 0.0 {
            return Err(refuse("the clearance must not be negative"));
        }
        let tongue = input.kind == PanelJointKind::TongueAndGroove;
        let thickness = match (&input.thickness, tongue) {
            (Some(v), true) => Some(value_in(self, v, Unit::MM)?),
            (None, true) => return Err(refuse("the joint needs a thickness")),
            (Some(_), false) => {
                return Err(refuse(
                    "this kind of joint does not use the field thickness",
                ));
            }
            (None, false) => None,
        };
        let offset = match (&input.offset_thickness, tongue) {
            (Some(v), true) => value_in(self, v, Unit::MM)?,
            (Some(_), false) => {
                return Err(refuse(
                    "this kind of joint does not use the field offset_thickness",
                ));
            }
            (None, _) => 0.0,
        };
        if thickness.is_some_and(|t| t.is_nan() || t <= 0.0) {
            return Err(refuse("the tongue's thickness must be greater than zero"));
        }
        // Where the panel's edge meets the other part.
        let m = meeting(&a, &b, 0.0).ok_or_else(|| {
            refuse(
                "the panel's edge does not meet the other part: place the edge on the other \
                 part's face",
            )
        })?;
        let square = (0..3).any(|i| {
            let mut e = [0.0; 3];
            e[i] = 1.0;
            dot(b.placement.apply_vector(e), m.n).abs() > 1.0 - 1e-6
        });
        if !square {
            return Err(refuse("the panel and the other part must meet square"));
        }
        let (b_lo, b_hi) = b.extent(m.n);
        if depth + clearance >= b_hi - b_lo - MEETS {
            return Err(refuse(format!(
                "the joint ({} mm deep with the clearance) goes through the other part ({} mm \
                 thick)",
                round(depth + clearance),
                round(b_hi - b_lo)
            )));
        }
        // The size that grows.
        let meta = a.info.meta.panel.clone().unwrap_or_default();
        let (what, name) = if m.axis == 0 {
            ("width", meta.width)
        } else {
            ("height", meta.height)
        };
        let def = a
            .info
            .def
            .clone()
            .ok_or_else(|| refuse("the panel is not made from a library part"))?;
        let Some(name) = name.filter(|n| def.parameters.contains_key(n)) else {
            return Err(refuse(format!(
                "the panel's {what} is fixed: it cannot grow into the joint"
            )));
        };
        let source = SourceUse {
            def: a
                .info
                .source
                .clone()
                .ok_or_else(|| refuse("the panel is not made from a library part"))?,
            new: false,
            meta: a.info.meta.clone(),
            config: def.config.clone(),
            region: None,
        };
        let values = part_option_values(&def, self.parameters());
        let now = match values.get(&name) {
            Some(PartValue::Number(size)) => *size,
            _ => f64::NAN,
        };
        let sized = |size: f64| -> Vec<(String, PartValue)> {
            values
                .iter()
                .map(|(n, v)| {
                    let value = if *n == name {
                        PartValue::Number(size)
                    } else {
                        v.clone()
                    };
                    (n.clone(), value)
                })
                .collect()
        };
        let (Some(old), Some(new)) = (
            evaluated(self, &source, &sized(now))?.1,
            evaluated(self, &source, &sized(now + depth))?.1,
        ) else {
            return Err(refuse("the panel has no material"));
        };
        let k = m.axis;
        if ((new.max[k] - new.min[k]) - (old.max[k] - old.min[k]) - depth).abs() > MEETS {
            return Err(refuse(format!(
                "the panel's {what} does not set its size along the joint"
            )));
        }
        // The panel moves so that its other edges stay: its far side where
        // it was.
        let delta = if m.sign > 0.0 {
            old.min[k] - new.min[k]
        } else {
            old.max[k] - new.max[k]
        };
        let mut moved = [0.0; 3];
        moved[k] = delta;
        // Held as Panel places a panel: rigid, its own origin on the frame,
        // not flipped or turned, so the frame's axes are its own.
        let joint = a
            .info
            .record
            .joint
            .ok_or_else(|| refuse("the panel is not placed by a joint: it cannot grow"))?;
        let Some(FeatureDef::Joint(j)) = self.feature(joint).map(|e| &e.def) else {
            return Err(refuse("the panel is not placed by a joint: it cannot grow"));
        };
        let turned = j
            .angle
            .and_then(|id| self.parameters().value(id))
            .is_some_and(|angle| angle.abs() > 1e-12);
        if j.kind != JointKind::Rigid
            || j.flip
            || turned
            || j.a.frame_override.is_some()
            || j.a.geometry != GeomRef::Origin(OriginDatum::Xy)
        {
            return Err(refuse(
                "the panel is not placed as Panel places one: it cannot grow into the joint",
            ));
        }
        let old_shift = j.b.frame_override.and_then(|o| o.shift).unwrap_or([0.0; 3]);
        let shift = std::array::from_fn(|i| tidy(old_shift[i] + moved[i]));
        // How it grows: the bound length that sets the size keeps setting
        // it, with the depth added; else the size's value.
        let id = def.parameters[&name];
        let bound = a.info.record.bound.iter().copied().find(|uid| {
            matches!(self.feature(*uid).map(|e| &e.def),
                Some(FeatureDef::BoundLength(bl)) if bl.parameter == id)
        });
        let FeatureDef::DerivedPart(def_input) = as_input(
            &self
                .feature(panel_part)
                .ok_or(ModelError::NoSuchFeature(panel_part))?
                .def,
            self.parameters(),
        ) else {
            return Err(refuse("the panel is not made from a library part"));
        };
        let growth = match bound {
            Some(uid) => Growth::Bound(uid),
            None => Growth::Value(plus(
                def_input
                    .parameters
                    .get(&name)
                    .unwrap_or(&ValueInput::Number(now)),
                depth,
            )),
        };
        // The cut in the other part, along the edge (u), across the
        // panel's thickness (v) and into the other part (n).
        let (au_lo, au_hi) = a.extent(m.u);
        let (av_lo, av_hi) = a.extent(m.v);
        let bu = b.extent(m.u);
        let bv = b.extent(m.v);
        let ru = across(au_lo, au_hi, clearance, bu);
        let rn = [m.at - PAST, m.at + depth + clearance];
        let mut tongue_range = None;
        let rv = match input.kind {
            PanelJointKind::Dado => across(av_lo, av_hi, clearance, bv),
            PanelJointKind::Rabbet => {
                if av_lo > bv.0 + MEETS && av_hi < bv.1 - MEETS {
                    return Err(refuse(
                        "a rabbet is cut at the other part's edge: the panel's face must be \
                         flush with that edge",
                    ));
                }
                across(av_lo, av_hi, clearance, bv)
            }
            PanelJointKind::TongueAndGroove => {
                let t = thickness.unwrap_or_default();
                let panel_thickness = av_hi - av_lo;
                if t >= panel_thickness - 1e-6 {
                    return Err(refuse(format!(
                        "the tongue ({} mm) must be thinner than the panel ({} mm)",
                        round(t),
                        round(panel_thickness)
                    )));
                }
                let middle = (av_lo + av_hi) / 2.0 + offset;
                let (lo, hi) = (middle - t / 2.0, middle + t / 2.0);
                if lo < av_lo - 1e-6 || hi > av_hi + 1e-6 {
                    return Err(refuse("the tongue's offset takes it past the panel's face"));
                }
                tongue_range = Some((lo.max(av_lo), hi.min(av_hi)));
                across(lo, hi, clearance, bv)
            }
        };
        let cut = cut_of(
            &b.placement,
            input.kind.cut_kind(),
            panel,
            [m.u, m.v, m.n],
            [ru, rv, rn],
            depth,
        );
        // The panel's cuts: its earlier ones stay where they are in the
        // host as it moves, then the tongue's shoulders.
        let mut panel_cuts = def_input.cuts.clone();
        for c in &mut panel_cuts {
            c.origin[k] = plus(&c.origin[k], -delta);
        }
        let mut shoulders = 0;
        if let Some((lo, hi)) = tongue_range {
            let placed = a.placement.after(&Transform::translation(moved));
            let ru = [au_lo - PAST, au_hi + PAST];
            let rn = [m.at, m.at + depth + PAST];
            // A shoulder of no thickness (a tongue flush with a face) is
            // left out.
            for (rv, thick) in [
                ([av_lo - PAST, lo], lo - av_lo),
                ([hi, av_hi + PAST], av_hi - hi),
            ] {
                if thick <= 1e-6 {
                    continue;
                }
                panel_cuts.push(cut_of(
                    &placed,
                    "tongue",
                    into,
                    [m.u, m.v, m.n],
                    [ru, rv, rn],
                    depth,
                ));
                shoulders += 1;
            }
        }
        Ok(PanelJointPlan {
            kind: input.kind,
            panel,
            into,
            panel_part,
            into_part,
            parameter: name,
            size: tidy(now + depth),
            depth,
            growth,
            joint,
            shift,
            cut,
            panel_cuts,
            shoulders,
        })
    }

    fn build_panel_joint(&mut self, input: &PanelJointInput) -> Result<PanelJointPlan, ModelError> {
        let plan = self.plan_panel_joint(input)?;
        let host = self.build_host();
        self.state().editable(host)?;
        let label = plan.kind.label().to_owned();
        self.apply(|state| {
            let cut = plan.cut.clone();
            edit_part(state, plan.into_part, |def| def.cuts.push(cut))?;
            let cuts = plan.panel_cuts.clone();
            let (name, growth) = (plan.parameter.clone(), plan.growth.clone());
            edit_part(state, plan.panel_part, |def| {
                def.cuts = cuts;
                if let Growth::Value(value) = growth {
                    def.parameters.insert(name, value);
                }
            })?;
            if let Growth::Bound(bound) = &plan.growth {
                let depth = plan.depth;
                edit_bound(state, *bound, |b| {
                    b.add = Some(match &b.add {
                        Some(add) => plus(add, depth),
                        None => ValueInput::Number(tidy(depth)),
                    });
                })?;
            }
            let shift = plan.shift;
            edit_joint(state, plan.joint, |j| {
                let mut o = j.b.frame_override.unwrap_or_default();
                o.shift = (shift != [0.0; 3]).then_some(shift);
                j.b.frame_override = (o != Default::default()).then_some(o);
            })?;
            Ok((label, plan.clone()))
        })
    }
}

/// The kinds of the cut a panel joint makes in the other part.
const CUT_KINDS: [&str; 3] = ["dado", "rabbet", "groove"];

/// Whether a cut of a derived part is a panel joint's, made for the panel
/// it names.
pub(crate) fn is_panel_joint_cut<P>(cut: &PartCut<P>) -> bool {
    cut.with.is_some() && cut.junction.is_none() && CUT_KINDS.contains(&cut.kind.as_str())
}

/// The joints between a panel and another part taken away (mitcad#7845),
/// worked out on the document as it is: the reverse of
/// [`PanelJointBuild::build_panel_joint`]. The other part's cuts and a
/// tongue's shoulders go, and the panel is as large as before, its other
/// edges where they are.
#[derive(Debug, Clone)]
pub(crate) struct PanelJointRemoval {
    panel: ComponentUid,
    into: ComponentUid,
    panel_part: FeatureUid,
    into_part: FeatureUid,
    /// The panel's sizes that shrink, by its parameters' names.
    values: Vec<(String, ValueInput)>,
    /// The bound lengths that set the others, with their `add` after it.
    bounds: Vec<(FeatureUid, Option<ValueInput>)>,
    joint: FeatureUid,
    shift: V3,
    /// How far the panel's own origin moves in its coordinates: its other
    /// cuts stay where they are.
    moved: V3,
}

/// A stored value less `by`: the text as it was before a joint added it,
/// else a number, else the expression less it.
fn less(params: &mitcad_model::parameters::Parameters, id: ParamId, by: f64) -> ValueInput {
    let value = params.value(id).unwrap_or(0.0);
    let Some(parameter) = params.get(id) else {
        return ValueInput::Number(tidy(value - by));
    };
    let text = parameter.expression().trim();
    if let Some(before) = text.strip_suffix(&format!(" + {}", round(tidy(by)))) {
        return ValueInput::Name(before.to_owned());
    }
    if parameter.expr().references().is_empty() {
        return ValueInput::Number(tidy(value - by));
    }
    plus(&ValueInput::Name(text.to_owned()), -by)
}

/// What taking the joints of `panel` in `into` away changes, or why it
/// cannot be done, in words.
pub(crate) fn plan_panel_joint_removal<K: Kernel>(
    doc: &Document<K>,
    panel: ComponentUid,
    into: ComponentUid,
) -> Result<PanelJointRemoval, ModelError> {
    let gone = || refuse("the panel joint's parts are no longer placed as Build places them");
    let a = doc.member(panel).ok_or_else(gone)?;
    let b = doc.member(into).ok_or_else(gone)?;
    let panel_part = a.info.part.ok_or_else(gone)?;
    let into_part = b.info.part.ok_or_else(gone)?;
    let def = a.info.def.clone().ok_or_else(gone)?;
    let depths: Vec<f64> = b
        .info
        .def
        .iter()
        .flat_map(|d| &d.cuts)
        .filter(|c| c.with == Some(panel) && is_panel_joint_cut(c))
        .filter_map(|c| c.depth)
        .collect();
    let joint = a.info.record.joint.ok_or_else(gone)?;
    let Some(FeatureDef::Joint(j)) = doc.feature(joint).map(|e| &e.def) else {
        return Err(gone());
    };
    let meta = a.info.meta.panel.clone().unwrap_or_default();
    let source = SourceUse {
        def: a.info.source.clone().ok_or_else(gone)?,
        new: false,
        meta: a.info.meta.clone(),
        config: def.config.clone(),
        region: None,
    };
    let values = part_option_values(&def, doc.parameters());
    let mut shrink: std::collections::BTreeMap<usize, (f64, f64)> = Default::default();
    for depth in depths {
        let m = meeting(&a, &b, depth).ok_or_else(|| {
            refuse(
                "the panel's edge is no longer in the joint: put the panel back into it, or \
                 delete the panel",
            )
        })?;
        let by = shrink.entry(m.axis).or_insert((0.0, 0.0));
        if m.sign > 0.0 {
            by.1 += depth;
        } else {
            by.0 += depth;
        }
    }
    let mut removal = PanelJointRemoval {
        panel,
        into,
        panel_part,
        into_part,
        values: Vec::new(),
        bounds: Vec::new(),
        joint,
        shift: j.b.frame_override.and_then(|o| o.shift).unwrap_or([0.0; 3]),
        moved: [0.0; 3],
    };
    for (k, (low, high)) in shrink {
        let by = low + high;
        let name = if k == 0 { &meta.width } else { &meta.height };
        let name = name
            .clone()
            .filter(|n| def.parameters.contains_key(n))
            .ok_or_else(gone)?;
        let Some(PartValue::Number(now)) = values.get(&name) else {
            return Err(gone());
        };
        let sized = |size: f64| -> Vec<(String, PartValue)> {
            values
                .iter()
                .map(|(n, v)| {
                    let value = if *n == name {
                        PartValue::Number(size)
                    } else {
                        v.clone()
                    };
                    (n.clone(), value)
                })
                .collect()
        };
        let (Some(old), Some(new)) = (
            evaluated(doc, &source, &sized(*now))?.1,
            evaluated(doc, &source, &sized(now - by))?.1,
        ) else {
            return Err(refuse("the panel has no material"));
        };
        // Its edge at the least side ends `low` further in than it is.
        removal.moved[k] = old.min[k] + low - new.min[k];
        let id = def.parameters[&name];
        let bound = a.info.record.bound.iter().copied().find_map(|uid| {
            match doc.feature(uid).map(|e| &e.def) {
                Some(FeatureDef::BoundLength(bl)) if bl.parameter == id => Some((uid, bl.add)),
                _ => None,
            }
        });
        match bound {
            Some((uid, add)) => {
                let add = add.map(|add| less(doc.parameters(), add, by));
                let none = matches!(&add, Some(ValueInput::Number(n)) if n.abs() < 1e-9);
                removal.bounds.push((uid, add.filter(|_| !none)));
            }
            None => removal
                .values
                .push((name.clone(), less(doc.parameters(), id, by))),
        }
    }
    for i in 0..3 {
        removal.shift[i] = tidy(removal.shift[i] + removal.moved[i]);
    }
    Ok(removal)
}

impl PanelJointRemoval {
    /// Takes the joints out of a state; what is gone already is left out.
    pub(crate) fn apply(&self, state: &mut DocState) -> Result<(), ModelError> {
        if state.position(self.into_part).is_some() {
            edit_part(state, self.into_part, |def| {
                def.cuts
                    .retain(|c| c.with != Some(self.panel) || !is_panel_joint_cut(c));
            })?;
        }
        if state.position(self.panel_part).is_none() || state.position(self.joint).is_none() {
            return Ok(());
        }
        edit_part(state, self.panel_part, |def| {
            def.cuts
                .retain(|c| c.with != Some(self.into) || c.kind != "tongue");
            for cut in &mut def.cuts {
                for (k, by) in self.moved.iter().enumerate() {
                    if by.abs() > 1e-12 {
                        cut.origin[k] = plus(&cut.origin[k], -by);
                    }
                }
            }
            for (name, value) in &self.values {
                def.parameters.insert(name.clone(), value.clone());
            }
        })?;
        for (bound, add) in &self.bounds {
            if state.position(*bound).is_some() {
                edit_bound(state, *bound, |b| b.add = add.clone())?;
            }
        }
        edit_joint(state, self.joint, |j| {
            let mut o = j.b.frame_override.unwrap_or_default();
            o.shift = (self.shift != [0.0; 3]).then_some(self.shift);
            j.b.frame_override = (o != Default::default()).then_some(o);
        })
    }
}
