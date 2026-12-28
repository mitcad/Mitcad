// SPDX-License-Identifier: MIT
//! A Wing Structure worked out on the evaluated wing, without a kernel
//! (mitcad#7196): the ribs with their outlines and openings, the spars'
//! members and what does not fit, for one half after the other. The
//! feature's solids are made from it ([`super::solids`]), and the query
//! `wing_structure_info` tells it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use mitcad_model_base::segments::{NamedSegment, sample};
use mitcad_wing::checks::{Finding, FindingKind, member_findings, rib_findings};
use mitcad_wing::envelope::{RibOutline, flat_outline};
use mitcad_wing::keys::BodyOf;
use mitcad_wing::layout::{Half, Layout, RibPlace, Seat, Stretch, layout, seat};
use mitcad_wing::openings::{Opening, openings};
use mitcad_wing::spars::{Member, members};
use mitcad_wing::{
    Boundary, Given, Refusal, RibKey, RibOrigin, RibRef, RibShape, Wing, WingSpec, Within,
};

use super::settings::{Override, Settings};
use super::{WingStructureDef, ids};
use crate::profile::SegmentGeometry;

/// What a rib is, with its group's and its override's values.
#[derive(Debug, Clone, PartialEq)]
pub struct Rib {
    pub place: RibPlace,
    pub shape: RibShape,
    pub seat: Seat,
    /// In its middle plane.
    pub outline: RibOutline,
    pub openings: Vec<Opening>,
    pub name: String,
    pub material: Option<String>,
}

/// A body of a spar.
#[derive(Debug, Clone, PartialEq)]
pub struct SparBody {
    pub member: Member,
    pub body: u32,
    pub name: String,
    pub material: Option<String>,
}

impl SparBody {
    /// The spar's id, with the panel's for one body of several, and `:m` on
    /// the mirrored half.
    pub fn key(&self, mirrored: bool) -> String {
        let Member { spar, panel, .. } = self.member;
        let panel = if panel == 0 {
            String::new()
        } else {
            format!(":p{panel}")
        };
        format!("s{spar}{panel}{}", if mirrored { ":m" } else { "" })
    }
}

/// One half's ribs, members and findings.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    pub half: Half,
    pub ribs: Vec<Rib>,
    pub spars: Vec<SparBody>,
    pub stretches: Vec<Stretch>,
    pub findings: Vec<Finding>,
}

/// An override or an exclusion that means no rib now.
#[derive(Debug, Clone, PartialEq)]
pub struct Unresolved {
    /// The rib's key; an override's as the definition has it.
    pub rib: String,
    /// The intervals of its stretch when it was named.
    pub of: Option<u32>,
    /// The rib was left out: the key is one of a group's `exclude`.
    pub excluded: bool,
    /// The ribs it can be given to: its stretch's, else its group's.
    pub choices: Vec<RibKey>,
}

/// The whole structure.
#[derive(Debug, Clone, PartialEq)]
pub struct Structure {
    pub halves: Vec<Fit>,
    pub unresolved: Vec<Unresolved>,
    /// Ribs that more than one override is for now.
    pub repeated: BTreeSet<RibKey>,
    /// What the overrides and exclusions themselves are told with, beside
    /// the halves' findings; its points lie on the first half.
    pub findings: Vec<Finding>,
    pub places: Places,
}

/// Where the ribs inside stretches are that a definition names, for those it
/// means by their numbers now: what they are stored with.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Places {
    /// Of each override.
    pub overrides: Vec<Option<Within>>,
    /// Of what each group leaves out.
    pub excluded: Vec<Vec<Option<Within>>>,
}

/// Evaluated wings kept for the values they were made of, so that an edit of
/// a structure does not work the same wing out again. Process-wide: a wing
/// is its values alone.
static KEPT: Mutex<VecDeque<(WingSpec, Arc<Wing>)>> = Mutex::new(VecDeque::new());

/// How many wings [`KEPT`] holds.
const KEPT_WINGS: usize = 4;

/// The evaluated wing of `spec`.
pub fn evaluated(spec: &WingSpec) -> Result<Arc<Wing>, String> {
    let kept = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, wing)) = kept().iter().find(|(of, _)| of == spec) {
        return Ok(Arc::clone(wing));
    }
    // Worked out without the lock: others go on meanwhile.
    let wing = Arc::new(Wing::new(spec)?);
    let mut wings = kept();
    wings.push_front((spec.clone(), Arc::clone(&wing)));
    wings.truncate(KEPT_WINGS);
    Ok(wing)
}

/// What a structure given up halfway fails with; nobody reads it.
pub const STOPPED: &str = "the wing structure was canceled";

/// Works out the structure on `halves`; `stop` tells that nobody wants the
/// result any more.
pub fn structure<P>(
    wing: &Wing,
    spec: &WingSpec,
    def: &WingStructureDef<P>,
    settings: &Settings,
    halves: &[Half],
    stop: &dyn Fn() -> bool,
) -> Result<Structure, Refusal> {
    let mut layouts = Vec::with_capacity(halves.len());
    for half in halves {
        layouts.push(layout(wing, &settings.panels, *half, &settings.groups)?);
    }
    let mut out = Vec::with_capacity(halves.len());
    // Whether each override means a rib on some half.
    let mut used = vec![false; settings.overrides.len()];
    // The ribs with two overrides, and where they are.
    let mut repeated: BTreeMap<RibKey, Vec<[f64; 3]>> = BTreeMap::new();
    for (half, layout) in halves.iter().zip(&layouts) {
        let resolved = resolved(layout, *half, &settings.overrides, &mut used);
        let fitted = fit(wing, spec, def, settings, *half, layout, &resolved, stop)?;
        for (i, (key, _)) in resolved.iter().enumerate() {
            if resolved[..i].iter().any(|(other, _)| other == key) {
                repeated.entry(*key).or_insert_with(|| {
                    let there = fitted.ribs.iter().filter(|rib| key.covers(&rib.place.key));
                    there.map(|rib| rib.seat.at).collect()
                });
            }
        }
        out.push(fitted);
    }
    let mut unresolved = Vec::new();
    let mut findings = Vec::new();
    for (key, points) in &repeated {
        findings.push(Finding {
            kind: FindingKind::UnresolvedOverride,
            rib: Some(*key),
            spars: Vec::new(),
            message: "Two single ribs with values of their own are the same rib now: remove one \
                      of them."
                .to_owned(),
            points: points.clone(),
            amount: None,
        });
    }
    for (one, of) in settings
        .overrides
        .iter()
        .zip(&def.overrides)
        .zip(&used)
        .filter(|(_, used)| !**used)
        .map(|(both, _)| both)
    {
        unresolved.push(Unresolved {
            rib: of.rib.clone(),
            of: of.of,
            excluded: false,
            choices: choices(&one.rib.key, &layouts),
        });
        findings.push(Finding {
            kind: FindingKind::UnresolvedOverride,
            rib: Some(one.rib.key),
            spars: Vec::new(),
            message: "A rib that has values of its own is not there any more: choose a rib for \
                      them or remove them."
                .to_owned(),
            points: old_place(wing, &one.rib).into_iter().collect(),
            amount: None,
        });
    }
    for one in settings.groups.iter().flat_map(|group| &group.exclude) {
        let there = halves
            .iter()
            .zip(&layouts)
            .any(|(half, layout)| of_half(&one.key, *half) && layout.resolve(one).is_some());
        if there {
            continue;
        }
        unresolved.push(Unresolved {
            rib: one.key.to_string(),
            of: match one.given {
                Given::Key => None,
                Given::Of(of) | Given::Within(Within { of, .. }) => Some(of),
            },
            excluded: true,
            choices: choices(&one.key, &layouts),
        });
        findings.push(Finding {
            kind: FindingKind::UnresolvedOverride,
            rib: Some(one.key),
            spars: Vec::new(),
            message: "A rib that was left out is not there any more: choose again which ribs are \
                      left out."
                .to_owned(),
            points: old_place(wing, one).into_iter().collect(),
            amount: None,
        });
    }
    for one in &settings.overrides {
        let gone: Vec<u32> = one
            .cut_spars()
            .filter(|number| !settings.spars.iter().any(|spar| spar.number == *number))
            .collect();
        if !gone.is_empty() {
            findings.push(Finding {
                kind: FindingKind::UnresolvedOverride,
                rib: Some(one.rib.key),
                spars: gone,
                message: "A rib has an opening of its own for a spar that the structure does \
                          not have any more: remove the opening from the rib."
                    .to_owned(),
                points: old_place(wing, &one.rib).into_iter().collect(),
                amount: None,
            });
        }
    }
    // The stretches are the same on both halves.
    let place = |one: &RibRef| layouts.first()?.numbered(one);
    let places = Places {
        overrides: settings
            .overrides
            .iter()
            .map(|one| place(&one.rib))
            .collect(),
        excluded: settings
            .groups
            .iter()
            .map(|group| group.exclude.iter().map(place).collect())
            .collect(),
    };
    Ok(Structure {
        halves: out,
        unresolved,
        repeated: repeated.into_keys().collect(),
        findings,
        places,
    })
}

/// Whether a key names ribs of `half`: one of the mirrored half alone none
/// of the other.
fn of_half(key: &RibKey, half: Half) -> bool {
    half.mirrored || !key.mirrored
}

/// The overrides with the ribs of `layout` they mean now; those for both
/// halves first, so that one for the mirrored half alone lies over them.
fn resolved<'a>(
    layout: &Layout,
    half: Half,
    overrides: &'a [Override],
    used: &mut [bool],
) -> Vec<(RibKey, &'a Override)> {
    let mut out = Vec::new();
    for (one, used) in overrides.iter().zip(used) {
        if !of_half(&one.rib.key, half) {
            continue;
        }
        if let Some(key) = layout.resolve(&one.rib) {
            *used = true;
            out.push((key, one));
        }
    }
    out.sort_by_key(|(key, _)| key.mirrored);
    out
}

/// The ribs of `layouts` in the stretch of `key`, else in its group, else
/// all.
fn choices(key: &RibKey, layouts: &[Layout]) -> Vec<RibKey> {
    let keys = || {
        layouts
            .iter()
            .flat_map(|layout| &layout.ribs)
            .map(|rib| rib.key)
    };
    let stretch: Vec<RibKey> = match key.origin {
        RibOrigin::Inside { panel, .. } => keys()
            .filter(|other| {
                other.group == key.group
                    && matches!(other.origin, RibOrigin::Inside { panel: of, .. } if of == panel)
            })
            .collect(),
        _ => Vec::new(),
    };
    if !stretch.is_empty() {
        return stretch;
    }
    let group: Vec<RibKey> = keys().filter(|other| other.group == key.group).collect();
    if group.is_empty() {
        keys().collect()
    } else {
        group
    }
}

/// Where a rib inside a stretch was, on the chord: its share of the way
/// between the ends the stretch had. None where one of them is gone, or the
/// definition does not say.
fn old_place(wing: &Wing, one: &RibRef) -> Option<[f64; 3]> {
    let Given::Within(was) = one.given else {
        return None;
    };
    let along = |end: Boundary| match end {
        Boundary::Panel(number) => {
            let panel = wing.panels().iter().find(|p| p.number == number)?;
            Some(panel.end)
        }
        Boundary::Root | Boundary::Tip => Some(0.0),
    };
    let (start, end) = (along(was.between[0])?, along(was.between[1])?);
    let z = start + (end - start) * was.share;
    let placement = wing.placement(z);
    Some([placement.x, placement.y, z])
}

/// One half worked out.
#[allow(clippy::too_many_arguments)]
fn fit<P>(
    wing: &Wing,
    spec: &WingSpec,
    def: &WingStructureDef<P>,
    settings: &Settings,
    half: Half,
    layout: &Layout,
    overrides: &[(RibKey, &Override)],
    stop: &dyn Fn() -> bool,
) -> Result<Fit, Refusal> {
    let mirrored = |name: String| {
        if half.mirrored {
            format!("{name} (mirrored)")
        } else {
            name
        }
    };
    let mut spars = Vec::new();
    let mut findings = Vec::new();
    for (given, spar) in settings.spars.iter().zip(&def.spars) {
        let bodies = members(wing, &settings.panels, given, settings.skin)?;
        let several = bodies.len() > 1;
        for member in bodies {
            let name = ids::spar_name(spar);
            let name = match spec.panels.iter().find(|p| p.number == member.panel) {
                Some(panel) if several => format!("{name} {}", panel.name),
                _ => name.to_owned(),
            };
            spars.push(SparBody {
                body: BodyOf::Spar {
                    spar: member.spar,
                    panel: member.panel,
                    mirrored: half.mirrored,
                }
                .number()
                .map_err(|why| Refusal::spar(why, given.number))?,
                name: mirrored(name),
                material: spar.material.clone(),
                member,
            });
        }
    }
    let members: Vec<Member> = spars.iter().map(|spar| spar.member.clone()).collect();
    let mut shaped = Vec::with_capacity(layout.ribs.len());
    for place in &layout.ribs {
        let number = place.key.group;
        let (Some(group), Some(own)) = (
            settings.groups.iter().find(|group| group.number == number),
            def.ribs
                .iter()
                .find(|group| ids::group_number(&group.id) == Ok(number)),
        ) else {
            continue;
        };
        let over: Vec<&Override> = overrides
            .iter()
            .filter(|(key, _)| key.covers(&place.key))
            .map(|(_, one)| *one)
            .collect();
        let mut shape = group.shape;
        for one in &over {
            shape = one
                .shape(&shape)
                .map_err(|why| Refusal::rib(why, place.key))?;
        }
        shaped.push((place, own, over, shape));
    }
    // What a rib of a pair at an end leaves for the other one.
    let thicknesses: BTreeMap<RibKey, f64> = shaped
        .iter()
        .map(|(place, _, _, shape)| (place.key, shape.thickness))
        .collect();
    let mut ribs = Vec::with_capacity(shaped.len());
    for (place, own, over, shape) in shaped {
        if stop() {
            return Err(STOPPED.to_owned().into());
        }
        let behind = place
            .behind
            .and_then(|key| thicknesses.get(&key))
            .copied()
            .unwrap_or(0.0);
        let seat = seat(
            wing,
            &settings.panels,
            place,
            &shape,
            behind,
            &settings.spars,
        )
        .map_err(|why| Refusal::rib(why, place.key))?;
        let outline =
            flat_outline(wing, &seat, &shape).map_err(|why| Refusal::rib(why, place.key))?;
        let openings = openings(&seat, &outline, shape.mode, &members, &|spar| {
            settings.cutout(spar, &over)
        })
        .map_err(|why| Refusal::rib(why, place.key))?;
        findings.extend(rib_findings(
            place.key,
            &seat,
            &outline,
            &openings,
            settings.minimum_material,
        ));
        ribs.push(Rib {
            name: mirrored(format!("{} {}", ids::group_name(own), place.number)),
            material: over
                .iter()
                .rev()
                .find_map(|one| one.material())
                .or(own.material.as_deref())
                .map(str::to_owned),
            place: *place,
            shape,
            seat,
            outline,
            openings,
        });
    }
    findings.extend(member_findings(wing, settings.skin, &members)?);
    Ok(Fit {
        half,
        ribs,
        spars,
        stretches: layout.stretches.clone(),
        findings,
    })
}

/// The pieces a curve of an outline is drawn with.
const DRAWN: usize = 32;

/// The line along the segments of an outline, the first point again at its
/// end.
pub fn drawn(segments: &[NamedSegment]) -> Vec<[f64; 2]> {
    let mut line: Vec<[f64; 2]> = Vec::new();
    for segment in segments {
        let points = match &segment.geometry {
            SegmentGeometry::Line { start, end } => vec![*start, *end],
            curve @ (SegmentGeometry::Ellipse { .. } | SegmentGeometry::EllipseArc { .. }) => {
                curve.sample()
            }
            curve => sample(curve, DRAWN),
        };
        // A segment starts where the one before ends.
        let skipped = usize::from(!line.is_empty());
        line.extend(points.into_iter().skip(skipped));
    }
    if let (Some(first), Some(last)) = (line.first().copied(), line.last().copied())
        && (first[0] - last[0]).hypot(first[1] - last[1]) > 1e-9
    {
        line.push(first);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(geometry: SegmentGeometry) -> NamedSegment {
        NamedSegment {
            name: "edge".to_owned(),
            geometry,
        }
    }

    /// A half disk of radius 2: the straight edge once, 32 pieces of the arc
    /// and the first point again.
    #[test]
    fn an_outline_is_drawn_once_round() {
        let line = drawn(&[
            segment(SegmentGeometry::Line {
                start: [-2.0, 0.0],
                end: [2.0, 0.0],
            }),
            segment(SegmentGeometry::Arc {
                center: [0.0, 0.0],
                radius: 2.0,
                start_angle: 0.0,
                end_angle: std::f64::consts::PI,
            }),
        ]);
        assert_eq!(line.len(), 34);
        let (first, last) = (line[0], line[33]);
        assert!((first[0] - last[0]).hypot(first[1] - last[1]) < 1e-9);
        // The top of the arc is its 16th piece's end.
        assert!(
            line[17][0].abs() < 1e-9 && (line[17][1] - 2.0).abs() < 1e-9,
            "{:?}",
            line[17]
        );
    }

    /// An outline whose last segment does not come back is closed.
    #[test]
    fn an_open_outline_is_closed() {
        let corners = [[0.0, 0.0], [3.0, 0.0], [0.0, 4.0]];
        let sides = [0, 1].map(|i: usize| {
            segment(SegmentGeometry::Line {
                start: corners[i],
                end: corners[i + 1],
            })
        });
        assert_eq!(
            drawn(&sides),
            [corners[0], corners[1], corners[2], corners[0]]
        );
    }
}
