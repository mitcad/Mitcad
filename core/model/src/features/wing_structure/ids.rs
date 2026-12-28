// SPDX-License-Identifier: MIT
//! The ids of a Wing Structure's definition and what it names by them,
//! checked without any value (mitcad#7196, docs/wings.md): as the feature is
//! added or edited, and again as it is evaluated, for the source can have
//! changed since.

use std::collections::BTreeSet;

use mitcad_wing::keys::{MAX_EXTRA, MAX_GROUP, MAX_SPAR};
use mitcad_wing::{Boundary, Given, Refusal, RibKey, RibRef, Within};

use super::WingStructureDef;
use super::parts::{
    ExcludedRib, RibDistribution, RibGroupDef, RibOrientation, RibOverrideDef, SparDef, SparEndDef,
    SparPathDef,
};
use crate::ids::parse_number;
use crate::notice::said;

/// What a rib group and a spar without a name are called.
pub const RIB: &str = "Rib";
pub const SPAR: &str = "Spar";

/// A name given by a person, without the space around it; none for an empty
/// one.
fn given(name: &Option<String>) -> Option<&str> {
    name.as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

pub fn group_name<P>(group: &RibGroupDef<P>) -> &str {
    given(&group.name).unwrap_or(RIB)
}

pub fn spar_name<P>(spar: &SparDef<P>) -> &str {
    given(&spar.name).unwrap_or(SPAR)
}

/// The number of the id `text`: `prefix` and 1 to `max`.
fn number(text: &str, prefix: &str, max: u32) -> Option<u32> {
    parse_number(text, prefix).filter(|number| (1..=max).contains(number))
}

pub fn group_number(id: &str) -> Result<u32, String> {
    number(id, "r", MAX_GROUP).ok_or_else(|| {
        said(
            "a rib group has an id that is not a rib group's",
            format!("a rib group's id is r1 to r{MAX_GROUP}, not \"{id}\""),
        )
    })
}

pub fn spar_number(id: &str) -> Result<u32, String> {
    number(id, "s", MAX_SPAR).ok_or_else(|| {
        said(
            "a spar has an id that is not a spar's",
            format!("a spar's id is s1 to s{MAX_SPAR}, not \"{id}\""),
        )
    })
}

pub fn extra_number(id: &str) -> Result<u32, String> {
    number(id, "x", MAX_EXTRA).ok_or_else(|| {
        said(
            "an extra rib or a position has an id that is not one's",
            format!("an extra rib's or a position's id is x1 to x{MAX_EXTRA}, not \"{id}\""),
        )
    })
}

/// The panel `id` among `panels`, the numbers of those that can be named.
pub fn panel_number(id: &str, panels: &[u32]) -> Result<u32, String> {
    parse_number::<u32>(id, "p")
        .filter(|number| panels.contains(number))
        .ok_or_else(|| {
            said(
                "a panel that the structure names is not among its panels: the wing no longer \
                 has it, or it is not chosen",
                format!(
                    "\"{id}\" is not among the structure's panels, {}",
                    panels
                        .iter()
                        .map(|number| format!("p{number}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
        })
}

/// The end of a panel that `text` names: `root`, `tip` or a panel's id.
pub fn boundary(text: &str, panels: &[u32]) -> Result<Boundary, String> {
    match text {
        "root" => Ok(Boundary::Root),
        "tip" => Ok(Boundary::Tip),
        panel => panel_number(panel, panels).map(Boundary::Panel),
    }
}

/// Why two overrides that mean the rib `key` are refused.
pub fn repeated(key: &RibKey) -> String {
    said(
        "two overrides are for the same rib",
        format!("two overrides are for the rib {key}"),
    )
}

/// The key of a rib as an override names it: `r1:p1.3`.
pub fn rib_key(text: &str) -> Result<RibKey, String> {
    text.parse::<RibKey>().map_err(|_| {
        said(
            "an override does not say which rib it is for",
            format!("\"{text}\" is not a rib's key, as \"r1:root\", \"r1:p1.3\" or \"r1:x1\""),
        )
    })
}

/// Where a rib of a stretch was in it, as far as the definition says. The
/// ends need not be there any more: that is told on the wing.
fn placed(
    rib: &str,
    of: Option<u32>,
    between: Option<&[String; 2]>,
    share: Option<f64>,
) -> Result<Given, String> {
    if of == Some(0) {
        return Err(said(
            "a rib was named in a stretch without intervals",
            format!("{rib}: \"of\" must be 1 or more"),
        ));
    }
    const PART: &str = "the definition says only a part of where a rib was";
    let (of, [from, to], share) = match (of, between, share) {
        (None, None, None) => return Ok(Given::Key),
        (Some(of), None, None) => return Ok(Given::Of(of)),
        (Some(of), Some(between), Some(share)) if share > 0.0 && share < 1.0 => {
            (of, between, share)
        }
        _ => {
            return Err(said(
                PART,
                format!(
                    "{rib}: \"of\", \"between\" and \"share\" (more than 0, less than 1) belong \
                     together; leave all of them out for the rib as it is now"
                ),
            ));
        }
    };
    let end = |text: &str| {
        if text == "root" {
            return Ok(Boundary::Root);
        }
        parse_number(text, "p").map(Boundary::Panel).ok_or_else(|| {
            said(
                PART,
                format!(
                    "{rib}: each end in \"between\" is \"root\" or the id of a section, not \
                     \"{text}\""
                ),
            )
        })
    };
    Ok(Given::Within(Within {
        of,
        between: [end(from)?, end(to)?],
        share,
    }))
}

/// The rib an override is for.
pub fn overridden<P>(one: &RibOverrideDef<P>) -> Result<RibRef, String> {
    Ok(RibRef {
        key: rib_key(&one.rib)?,
        given: placed(&one.rib, one.of, one.between.as_ref(), one.share)?,
    })
}

/// A rib that the group with the number `group` leaves out.
pub fn excluded(one: &ExcludedRib, group: u32) -> Result<RibRef, String> {
    let key = excluded_key(one.rib(), group)?;
    let given = match one {
        ExcludedRib::Key(_) => Given::Key,
        ExcludedRib::Placed(one) => placed(&one.rib, one.of, one.between.as_ref(), one.share)?,
    };
    Ok(RibRef { key, given })
}

/// The key of a rib that a group leaves out, without the group: `p1.3`. One
/// with the group's own is taken too.
fn excluded_key(text: &str, group: u32) -> Result<RibKey, String> {
    let whole = if text.starts_with('r') && text.contains(':') {
        text.to_owned()
    } else {
        format!("r{group}:{text}")
    };
    whole
        .parse::<RibKey>()
        .ok()
        .filter(|key| key.group == group)
        .ok_or_else(|| {
            said(
                "a rib group leaves out a rib that is not one of its own",
                format!(
                    "\"{text}\" is not the key of a rib of r{group}, as \"p1.3\", \"tip\" or \
                     \"x1\""
                ),
            )
        })
}

/// The panels that the definition names, by their numbers: what stands for
/// the source's where only the definition is known.
pub fn named_panels<P>(def: &WingStructureDef<P>) -> Vec<u32> {
    let groups = def.ribs.iter().flat_map(|group| {
        group
            .panels
            .iter()
            .chain(&group.doubled)
            .chain(group.extra.iter().map(|extra| &extra.panel))
    });
    let ends = def
        .spars
        .iter()
        .flat_map(|spar| [&spar.start.panel, &spar.end.panel]);
    let named: BTreeSet<u32> = def
        .panels
        .iter()
        .chain(groups)
        .chain(ends)
        .filter_map(|id| parse_number(id, "p"))
        .collect();
    named.into_iter().collect()
}

/// The structure's panels, from the root: the numbers of the source's
/// (`source`, in its order) that it chooses.
pub fn chosen_panels<P>(def: &WingStructureDef<P>, source: &[u32]) -> Result<Vec<u32>, String> {
    if def.panels.is_empty() {
        return Ok(source.to_vec());
    }
    let mut chosen = BTreeSet::new();
    for id in &def.panels {
        if !chosen.insert(panel_number(id, source)?) {
            return Err("a panel is chosen twice".to_owned());
        }
    }
    Ok(source
        .iter()
        .copied()
        .filter(|number| chosen.contains(number))
        .collect())
}

/// The definition names things that are there, each once. `source`: the
/// numbers of the source's panels.
pub fn check<P>(def: &WingStructureDef<P>, source: &[u32]) -> Result<(), Refusal> {
    if def.ribs.is_empty() && def.spars.is_empty() {
        return Err("a wing structure needs a rib group or a spar"
            .to_owned()
            .into());
    }
    let panels = chosen_panels(def, source)?;
    let mut spars = BTreeSet::new();
    for spar in &def.spars {
        let number = spar_number(&spar.id)?;
        if !spars.insert(number) {
            let why = said(
                "two spars have the same id",
                format!("two spars have the id {}", spar.id),
            );
            return Err(Refusal::spar(why, number));
        }
    }
    let mut groups = BTreeSet::new();
    for group in &def.ribs {
        let number = group_number(&group.id)?;
        if !groups.insert(number) {
            let why = said(
                "two rib groups have the same id",
                format!("two rib groups have the id {}", group.id),
            );
            return Err(Refusal::group(why, number));
        }
        check_group(def, group, number, &panels).map_err(|why| Refusal::group(why, number))?;
    }
    for spar in &def.spars {
        let number = spar_number(&spar.id)?;
        for end in [&spar.start, &spar.end] {
            check_end(spar, end, &panels).map_err(|why| Refusal::spar(why, number))?;
        }
    }
    // Which ribs two of them mean is told on the wing; two that say the same
    // are for one rib whatever it is. The share says nothing more: it is the
    // key's number of `of`. So no two have the same slots.
    let mut named: Vec<RibRef> = Vec::with_capacity(def.overrides.len());
    for one in &def.overrides {
        let rib = overridden(one)?;
        if named.iter().any(|other| same_rib(other, &rib)) {
            return Err(Refusal::rib(repeated(&rib.key), rib.key));
        }
        if let Some(RibOrientation::Spar { spar }) = &one.orientation {
            straight_spar(def, spar).map_err(|why| Refusal::rib(why, rib.key))?;
        }
        let mut cut = BTreeSet::new();
        for cutout in &one.cutouts {
            let number = spar_number(&cutout.spar).map_err(|why| Refusal::rib(why, rib.key))?;
            if !cut.insert(number) {
                let why = "an override changes the opening for one spar twice".to_owned();
                return Err(Refusal::spar(Refusal::rib(why, rib.key), number));
            }
        }
        named.push(rib);
    }
    Ok(())
}

/// Whether two references say the same rib of the same stretch, however it
/// is divided or placed now.
fn same_rib(a: &RibRef, b: &RibRef) -> bool {
    a.key == b.key
        && match (a.given, b.given) {
            (Given::Within(a), Given::Within(b)) => a.of == b.of && a.between == b.between,
            (a, b) => a == b,
        }
}

fn check_group<P>(
    def: &WingStructureDef<P>,
    group: &RibGroupDef<P>,
    number: u32,
    panels: &[u32],
) -> Result<(), Refusal> {
    let name = group_name(group);
    let own = group_panels(group, panels)?;
    for end in &group.doubled {
        boundary(end, &own)?;
    }
    for one in &group.exclude {
        excluded(one, number)?;
    }
    let mut extras = BTreeSet::new();
    let mut once = |id: &str| -> Result<(), String> {
        if extras.insert(extra_number(id)?) {
            return Ok(());
        }
        Err(said(
            format!("two extra ribs or positions of {name} have the same id"),
            format!(
                "two extra ribs or positions of {} have the id {id}",
                group.id
            ),
        ))
    };
    let one_place = |distance: &Option<P>, ratio: &Option<P>| {
        if distance.is_some() == ratio.is_some() {
            Err(format!(
                "an extra rib or a position of {name} is given by a distance or by a ratio, one \
                 of them"
            ))
        } else {
            Ok(())
        }
    };
    if let RibDistribution::Positions { positions } = &group.distribution {
        for position in positions {
            once(&position.id)?;
            one_place(&position.distance, &position.ratio)?;
        }
    }
    for extra in &group.extra {
        once(&extra.id)?;
        one_place(&extra.distance, &extra.ratio)?;
        panel_number(&extra.panel, &own)?;
    }
    if let RibOrientation::Spar { spar } = &group.orientation {
        straight_spar(def, spar)?;
    }
    Ok(())
}

/// The numbers of the group's panels among the structure's, from the root.
pub fn group_panels<P>(group: &RibGroupDef<P>, panels: &[u32]) -> Result<Vec<u32>, String> {
    if group.panels.is_empty() {
        return Ok(panels.to_vec());
    }
    let named = group
        .panels
        .iter()
        .map(|id| panel_number(id, panels))
        .collect::<Result<BTreeSet<_>, _>>()?;
    Ok(panels
        .iter()
        .copied()
        .filter(|number| named.contains(number))
        .collect())
}

/// That ribs can stand square to the spar `id`: a straight one, or one that is
/// straight in every panel, where each rib is square to its panel's piece.
fn straight_spar<P>(def: &WingStructureDef<P>, id: &str) -> Result<(), Refusal> {
    let spar = def.spars.iter().find(|spar| spar.id == id).ok_or_else(|| {
        said(
            "ribs are square to a spar that the structure does not have",
            format!("ribs are square to {id}, which the structure does not have"),
        )
    })?;
    if matches!(spar.path, SparPathDef::Straight | SparPathDef::PerPanel) {
        Ok(())
    } else {
        let why = format!(
            "ribs can only be square to a straight spar, and {} is not straight",
            spar_name(spar)
        );
        Err(Refusal::spar(why, spar_number(id)?))
    }
}

fn check_end<P>(spar: &SparDef<P>, end: &SparEndDef<P>, panels: &[u32]) -> Result<(), String> {
    panel_number(&end.panel, panels)?;
    let name = spar_name(spar);
    if end.at_ratio.is_some() == end.at_distance.is_some() {
        return Err(format!(
            "each end of {name} has its place in its panel by a distance or by a ratio, one of \
             them"
        ));
    }
    if end.chord_ratio.is_some() == end.chord_distance.is_some() {
        return Err(format!(
            "each end of {name} has its place on the chord by a distance or by a ratio, one of \
             them"
        ));
    }
    Ok(())
}
