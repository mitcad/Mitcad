// SPDX-License-Identifier: MIT
//! A drilling's tool from the holes it drills (hole recognition HR1):
//! `cam_holes` with `tool_search` answers `tool`, the
//! drill the holes call for in the places searched.
//!
//! The rule: a drill **in range** (from the holes' diameter less
//! Smaller by up to, to the diameter) wins, the largest one; else one
//! **larger** by up to Larger by up to, the smallest one, flagged as
//! oversize (never for tapped holes: their drill is the tap's). Its flutes
//! reach the deepest hole's depth, with the point where the hole ends in
//! one or goes through, and the Break-Through Depth through. Several in
//! reach: the setup's tool, then the machine's, the crib's, the
//! libraries' in order; then the shortest. An in-range pick still names
//! the larger drill there is ("also"). Holes of several diameters get no
//! tool: one drill can't suit them all.
//!
//! A tapped hole's wall is its thread's minor diameter as modelled (an
//! M3's 2.459): its drill is the tap drill the thread table gives
//! (`ThreadData::tap_drill`: 2.5; an M8's 6.75; 1/2-14 NPT's 17.473),
//! taken from Smaller by up to below it to [`TAP_DRILL_OVER`] above (an M8
//! gets the usual 6.8), the closest one; never Larger by up to.

use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::cam::library::{self, CamLibrary};
use crate::cam::tool_library as tl;
use crate::cam::{CamTool, ToolKind};

/// Smaller by up to and Larger by up to when left out (mm).
pub const SMALLER: f64 = 0.1;
pub const LARGER: f64 = 0.5;
const EPS: f64 = 1e-6;
/// How far over the tap drill a tapped hole's drill may be: the usual
/// sizes (6.8 for an M8's 6.75, 10.2 for an M12's 10.25).
pub const TAP_DRILL_OVER: f64 = 0.1;
/// Two holes' diameters within this are one diameter.
const SAME_DIAMETER: f64 = 1e-3;

/// `cam_holes`' `tool_search`: the range and the places not searched
/// (`setup`, `machine`, `crib`, a library as `user/<file id>` or
/// `project/<file id>`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolSearch {
    #[serde(default)]
    pub smaller: Option<f64>,
    #[serde(default)]
    pub larger: Option<f64>,
    #[serde(default)]
    pub skip: Vec<String>,
}

/// A place a drill may come from, in the order it is preferred.
#[derive(Debug, Clone)]
pub struct Place {
    /// `setup`, `machine`, `crib`, or the library's `user/<file id>`.
    pub key: String,
    /// In words: "this setup", "the machine", "the crib", its name.
    pub name: String,
    pub tools: Vec<PlaceTool>,
}

/// A tool of a place: a library's has its id there.
#[derive(Debug, Clone)]
pub struct PlaceTool {
    pub tool: CamTool,
    pub library_tool: Option<String>,
}

/// A hole the drilling drills, as the rule needs it.
#[derive(Debug, Clone)]
pub struct DrilledHole {
    pub diameter: f64,
    pub depth: f64,
    /// It ends in a drill point or goes through: the drill's point goes
    /// below its depth.
    pub point_below: bool,
    pub through: bool,
    /// A tapped hole's tap drill, as the thread table gives its thread's.
    pub tap_drill: Option<f64>,
    /// Its thread in words (`M8x1.25 - 6H`), for the answer's words.
    pub thread: Option<String>,
}

impl DrilledHole {
    /// The diameter its drill is chosen for.
    fn target(&self) -> f64 {
        self.tap_drill.unwrap_or(self.diameter)
    }
}

#[derive(Debug, Clone)]
struct Found<'a> {
    place: &'a Place,
    rank: usize,
    tool: &'a PlaceTool,
}

fn point_length(tool: &CamTool) -> f64 {
    match tool.shape {
        ToolKind::Drill { point_angle } if point_angle > 0.0 && point_angle < 180.0 => {
            tool.diameter / 2.0 / (point_angle.to_radians() / 2.0).tan()
        }
        _ => 0.0,
    }
}

/// The flute length the holes need of a tool.
fn flute_needed(holes: &[DrilledHole], tool: &CamTool, break_through: f64) -> f64 {
    flute_needed_with(holes, point_length(tool), break_through)
}

/// The same with the tool's point length.
fn flute_needed_with(holes: &[DrilledHole], point: f64, break_through: f64) -> f64 {
    holes
        .iter()
        .map(|h| {
            h.depth
                + if h.point_below { point } else { 0.0 }
                + if h.through { break_through } else { 0.0 }
        })
        .fold(0.0, f64::max)
}

fn number_words(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    format!("{r}")
}

/// The place and number in words: "T5", "T5 of the crib", "Milling metric".
fn where_words(found: &Found) -> String {
    match found.place.key.as_str() {
        "setup" | "machine" => format!("T{}", found.tool.tool.number),
        "crib" => format!("the crib's T{}", found.tool.tool.number),
        _ => found.place.name.clone(),
    }
}

fn found_json(found: &Found, need: f64) -> Value {
    let t = &found.tool.tool;
    let mut v = json!({
        "from": found.place.key,
        "place": found.place.name,
        "name": t.name,
        "diameter": t.diameter,
        "flute_length": t.flute_length,
        "flute_needed": (need * 1000.0).round() / 1000.0,
        "words": where_words(found),
        "tool": serde_json::to_value(t).unwrap_or(Value::Null),
    });
    if found.place.key == "setup" || found.place.key == "machine" || found.place.key == "crib" {
        v["number"] = json!(t.number);
    }
    if let Some(id) = &found.tool.library_tool {
        v["tool_id"] = json!(id);
    }
    v
}

/// The `tool` answer for the holes, from the places in their order.
pub fn suggest(
    holes: &[DrilledHole],
    places: &[Place],
    search: &ToolSearch,
    break_through: f64,
) -> Value {
    let smaller = search.smaller.unwrap_or(SMALLER).max(0.0);
    let larger = search.larger.unwrap_or(LARGER).max(0.0);
    let sources: Vec<Value> = places
        .iter()
        .map(|p| json!({"key": p.key, "name": p.name, "searched": !search.skip.contains(&p.key)}))
        .collect();
    if holes.is_empty() {
        return json!({"sources": sources, "holes": 0, "message": ""});
    }
    let mut diameters: Vec<f64> = Vec::new();
    for h in holes {
        if !diameters
            .iter()
            .any(|d| (d - h.target()).abs() < SAME_DIAMETER)
        {
            diameters.push(h.target());
        }
    }
    diameters.sort_by(f64::total_cmp);
    let threaded = holes.iter().any(|h| h.tap_drill.is_some());
    let mut answer = json!({
        "sources": sources,
        "holes": holes.len(),
        "diameters": diameters,
        "threaded": threaded,
        "smaller": smaller,
        "larger": larger,
    });
    if diameters.len() > 1 {
        answer["message"] = json!(format!(
            "{} hole diameters: one drill can't suit them all. Make Hole Operations makes one Drill for each size (or narrow the Diameter Range, or select by Same Diameter).",
            diameters.len()
        ));
        return answer;
    }
    let d = diameters[0];
    let drills: Vec<Found> = places
        .iter()
        .enumerate()
        .filter(|(_, p)| !search.skip.contains(&p.key))
        .flat_map(|(rank, p)| {
            p.tools
                .iter()
                .filter(|t| matches!(t.tool.shape, ToolKind::Drill { .. }) && t.tool.diameter > 0.0)
                .map(move |t| Found {
                    place: p,
                    rank,
                    tool: t,
                })
        })
        .collect();
    let need = |f: &Found| flute_needed(holes, &f.tool.tool, break_through);
    let long = |f: &Found| f.tool.tool.flute_length + EPS >= need(f);
    let top = if threaded { d + TAP_DRILL_OVER } else { d };
    let in_range = |f: &Found| {
        let t = f.tool.tool.diameter;
        t <= top + EPS && t >= d - smaller - EPS
    };
    let over = |f: &Found| {
        let t = f.tool.tool.diameter;
        t > d + EPS && t <= d + larger + EPS
    };
    // The best of some: by diameter (`largest` first or smallest), then
    // place, then the shortest flutes.
    let best = |list: Vec<&Found<'_>>, largest: bool| -> Option<usize> {
        let mut best: Option<&Found> = None;
        for f in list {
            let better = match best {
                None => true,
                Some(b) => {
                    let (fd, bd) = (f.tool.tool.diameter, b.tool.tool.diameter);
                    if (fd - bd).abs() > EPS {
                        if threaded {
                            // The closest to the tap drill.
                            (fd - d).abs() < (bd - d).abs()
                        } else if largest {
                            fd > bd
                        } else {
                            fd < bd
                        }
                    } else if f.rank != b.rank {
                        f.rank < b.rank
                    } else {
                        f.tool.tool.flute_length < b.tool.tool.flute_length
                    }
                }
            };
            if better {
                best = Some(f);
            }
        }
        best.and_then(|b| drills.iter().position(|x| std::ptr::eq(x, b)))
    };
    let pick_in = best(
        drills.iter().filter(|f| in_range(f) && long(f)).collect(),
        true,
    );
    let pick_over = if threaded {
        None
    } else {
        best(
            drills.iter().filter(|f| over(f) && long(f)).collect(),
            false,
        )
    };
    let short = best(
        drills.iter().filter(|f| in_range(f) && !long(f)).collect(),
        true,
    );
    let dw = number_words(d);
    let count = holes.len();
    let plural = if count == 1 { "hole" } else { "holes" };
    // "Ø6 holes", or "M8x1.25 holes (tap drill Ø6.75)" when tapped.
    let thread = holes.iter().find_map(|h| h.thread.clone());
    let what = match &thread {
        Some(t) => format!("{t} {plural} (tap drill Ø{dw})"),
        None => format!("Ø{dw} {plural}"),
    };
    let drill_word = if thread.is_some() {
        "tap drill"
    } else {
        "drill"
    };
    match (pick_in, pick_over) {
        (Some(i), also) => {
            let f = &drills[i];
            answer["pick"] = found_json(f, need(f));
            let mut words = format!(
                "{} Ø{} drill for the {count} {what}.",
                where_words(f),
                number_words(f.tool.tool.diameter)
            );
            if let Some(j) = also {
                let a = &drills[j];
                answer["also"] = found_json(a, need(a));
                words.push_str(&format!(
                    " Also a Ø{} drill: {}.",
                    number_words(a.tool.tool.diameter),
                    where_words(a)
                ));
            }
            answer["message"] = json!(words);
        }
        (None, Some(j)) => {
            let f = &drills[j];
            let oversize = f.tool.tool.diameter - d;
            answer["pick"] = found_json(f, need(f));
            answer["oversize"] = json!((oversize * 1000.0).round() / 1000.0);
            answer["message"] = json!(format!(
                "Ø{} drill for Ø{dw} {plural} ({}): {} mm oversize. OK for clearance holes?",
                number_words(f.tool.tool.diameter),
                where_words(f),
                number_words(oversize)
            ));
        }
        (None, None) => {
            if let Some(i) = short {
                let f = &drills[i];
                answer["short"] = found_json(f, need(f));
                answer["message"] = json!(format!(
                    "No Ø{dw} {drill_word} long enough: the {plural} {} {} mm of flute, {} has {} mm.",
                    if count == 1 { "needs" } else { "need" },
                    number_words(need(f)),
                    where_words(f),
                    number_words(f.tool.tool.flute_length)
                ));
            } else {
                answer["message"] = json!(format!(
                    "No Ø{dw} {drill_word}{} in the places searched.",
                    if threaded {
                        ""
                    } else {
                        " (or up to the oversize)"
                    }
                ));
            }
            // The tool to make: the holes' diameter, flutes long enough
            // with a 118° point.
            let point = d / 2.0 / 59.0_f64.to_radians().tan();
            let needed = flute_needed_with(holes, point, break_through);
            answer["make"] = json!({"diameter": d, "flute_length": (needed * 10.0).ceil() / 10.0});
        }
    }
    answer
}

/// Whether a tool cuts a Helical Bore: a flat or bull nose end mill.
pub fn bores(tool: &CamTool) -> bool {
    tool.engine()
        .is_ok_and(|t| t.shape.flat_bottom() && t.flat_width() > 0.0)
}

/// The most of a hole's diameter a bore's end mill takes by choice: wider,
/// the chips have little room (a narrower hole still gets one).
const BORE_SHARE: f64 = 0.8;
/// How much wider than the end mill a hole must be to be bored (mm).
const BORE_ROOM: f64 = 0.05;

/// The end mill at hand (the setup's and the machine's tools) that bores
/// holes of `diameter` whose floor is `depth` under the stock's top
/// (mitcad#6014): the widest up to [`BORE_SHARE`] of the hole, else the
/// widest that fits in it; reaching the floor. `{number, name, from,
/// place, diameter}`.
pub fn bore_pick(
    places: &[Place],
    search: &ToolSearch,
    diameter: f64,
    depth: f64,
) -> Option<Value> {
    let mut best: Option<(bool, f64, &Place, &CamTool)> = None;
    for place in places
        .iter()
        .filter(|p| matches!(p.key.as_str(), "setup" | "machine") && !search.skip.contains(&p.key))
    {
        for t in place.tools.iter().map(|t| &t.tool) {
            if !bores(t) || t.diameter > diameter - BORE_ROOM || t.length + EPS < depth {
                continue;
            }
            let roomy = t.diameter <= diameter * BORE_SHARE + EPS;
            if best.is_none_or(|(r, d, _, _)| (roomy && !r) || (roomy == r && t.diameter > d + EPS))
            {
                best = Some((roomy, t.diameter, place, t));
            }
        }
    }
    best.map(|(_, _, place, t)| {
        json!({"number": t.number, "name": t.name, "from": place.key, "place": place.name,
               "diameter": t.diameter})
    })
}

/// The cone of a tool that can spot: its half angle (radians) and the
/// diameter of its tip; a spot drill or a chamfer mill only.
fn spot_cone(tool: &CamTool) -> Option<(f64, f64)> {
    match tool.shape {
        ToolKind::SpotDrill { point_angle } if point_angle > 0.0 && point_angle < 180.0 => {
            Some((point_angle.to_radians() / 2.0, 0.0))
        }
        ToolKind::Chamfer {
            angle,
            tip_diameter,
        } if angle > 0.0 && angle < 180.0 => {
            Some((angle.to_radians() / 2.0, tip_diameter.max(0.0)))
        }
        _ => None,
    }
}

/// How deep a spotting tool's tip goes for a spot of `diameter`.
pub fn spot_depth(tool: &CamTool, diameter: f64) -> Option<f64> {
    let (half, tip) = spot_cone(tool)?;
    (diameter > tip + EPS).then(|| (diameter - tip) / 2.0 / half.tan())
}

/// The flute length a spotting tool needs for a spot of `diameter` whose
/// top is `above` under the stock top (mitcad#5406): Generate measures a
/// Spot's depth from its Top, the stock top when not set, so the stock
/// over the holes counts with the cone.
pub fn spot_flute_needed(tool: &CamTool, diameter: f64, above: f64) -> Option<f64> {
    spot_depth(tool, diameter).map(|depth| depth + above.max(0.0))
}

/// Make Hole Operations' spot tool (HR2): the tool that
/// spots every hole to `diameter` to start its drill. A tool at hand
/// first (this setup's, the machine's, the crib's), and of those a spot
/// drill before a chamfer mill; then the libraries' the same way. Of
/// several, the place's order, then the smallest. Its tip must be under
/// the spot and its body over it, and its flutes must reach from the
/// stock top to the spot's bottom, the holes' top being `above` under
/// the stock top (mitcad#5406): a tool too short is passed over (`short`,
/// named in the message), and without another one `make` says the flute
/// length a spot drill made for it needs.
pub fn spot_pick(places: &[Place], search: &ToolSearch, diameter: f64, above: f64) -> Value {
    let above = above.max(0.0);
    let at_hand = |p: &Place| matches!(p.key.as_str(), "setup" | "machine" | "crib");
    let spot = |t: &CamTool| matches!(t.shape, ToolKind::SpotDrill { .. });
    let fits = |t: &CamTool| {
        spot_cone(t).is_some_and(|(_, tip)| tip < diameter - EPS) && t.diameter > diameter - EPS
    };
    let need = |t: &CamTool| spot_flute_needed(t, diameter, above).unwrap_or(above);
    let long = |t: &CamTool| t.flute_length + EPS >= need(t);
    let key = |x: &Found| (!at_hand(x.place), !spot(&x.tool.tool), x.rank);
    // The best of the fitting tools long enough (`long`) or too short.
    let best_of = |long_enough: bool| -> Option<Found> {
        let mut best: Option<Found> = None;
        for (rank, p) in places
            .iter()
            .enumerate()
            .filter(|(_, p)| !search.skip.contains(&p.key))
        {
            for t in p
                .tools
                .iter()
                .filter(|t| fits(&t.tool) && long(&t.tool) == long_enough)
            {
                let f = Found {
                    place: p,
                    rank,
                    tool: t,
                };
                let better = match &best {
                    None => true,
                    Some(b) => {
                        let (fk, bk) = (key(&f), key(b));
                        if fk != bk {
                            fk < bk
                        } else {
                            f.tool.tool.diameter < b.tool.tool.diameter - EPS
                        }
                    }
                };
                if better {
                    best = Some(f);
                }
            }
        }
        best
    };
    let best = best_of(true);
    let short = best_of(false);
    let dw = number_words(diameter);
    // Why a tool too short is passed over, in words.
    let short_words = |f: &Found| {
        if above > EPS {
            format!(
                "{} has {} mm of flute, the spot needs {} mm from the stock top, {} mm over the holes' top.",
                where_words(f),
                number_words(f.tool.tool.flute_length),
                number_words(need(&f.tool.tool)),
                number_words(above)
            )
        } else {
            format!(
                "{} has {} mm of flute, the spot needs {} mm.",
                where_words(f),
                number_words(f.tool.tool.flute_length),
                number_words(need(&f.tool.tool))
            )
        }
    };
    let mut answer = match &best {
        Some(f) => {
            let depth = spot_depth(&f.tool.tool, diameter).unwrap_or(0.0);
            let kind = if spot(&f.tool.tool) {
                "spot drill"
            } else {
                "chamfer mill"
            };
            let mut words = format!(
                "{} Ø{} {kind} spots every hole to Ø{dw} ({} mm deep).",
                where_words(f),
                number_words(f.tool.tool.diameter),
                number_words(depth)
            );
            // A tool too short that would have come first: said why not.
            if let Some(s) = &short {
                let (sk, bk) = (key(s), key(f));
                if sk < bk || (sk == bk && s.tool.tool.diameter < f.tool.tool.diameter - EPS) {
                    words.push_str(&format!(" Not {}: {}", where_words(s), short_words(s)));
                }
            }
            json!({
                "pick": found_json(f, need(&f.tool.tool)),
                "diameter": diameter,
                "depth": (depth * 1000.0).round() / 1000.0,
                "message": words,
            })
        }
        None => {
            let words = match &short {
                Some(s) => format!(
                    "No spot drill or chamfer mill with flutes long enough for a Ø{dw} spot: {}",
                    short_words(s)
                ),
                None => format!(
                    "No spot drill or chamfer mill for a Ø{dw} spot in the places searched: the spotting is made without a tool."
                ),
            };
            // A 90° spot drill's cone is half the spot deep.
            let needed = above + diameter / 2.0;
            json!({
                "diameter": diameter,
                "message": words,
                "make": {"flute_length": (needed * 10.0).ceil() / 10.0},
            })
        }
    };
    if let Some(s) = &short {
        answer["short"] = found_json(s, need(&s.tool.tool));
    }
    if above > EPS {
        answer["stock_above"] = json!((above * 1000.0).round() / 1000.0);
    }
    answer
}
/// Make Hole Operations' tap for a tapped group (H7a): a
/// cutting tap of the thread's size (its diameter within 0.05 mm of the
/// major diameter), pitch and hand, its flutes at least `depth` long. A
/// tool at hand first (this setup's, the machine's, the crib's), then the
/// libraries', in the places' order, then the shortest flutes. A forming
/// tap is never taken: it wants a bigger drill than a cutting tap's.
pub fn tap_pick(
    places: &[Place],
    search: &ToolSearch,
    major: f64,
    pitch: f64,
    left_hand: bool,
    depth: f64,
) -> Value {
    let at_hand = |p: &Place| matches!(p.key.as_str(), "setup" | "machine" | "crib");
    let matches_thread = |t: &CamTool| {
        matches!(t.shape, ToolKind::Tap { pitch: p, left_hand: l, forming: false, .. }
            if (p - pitch).abs() < 1e-3 && l == left_hand)
            && (t.diameter - major).abs() < 0.05 + EPS
    };
    let mut best: Option<Found> = None;
    let mut short: Option<Found> = None;
    for (rank, p) in places
        .iter()
        .enumerate()
        .filter(|(_, p)| !search.skip.contains(&p.key))
    {
        for t in p.tools.iter().filter(|t| matches_thread(&t.tool)) {
            let f = Found {
                place: p,
                rank,
                tool: t,
            };
            let key = |x: &Found| (!at_hand(x.place), x.rank);
            if t.tool.flute_length + EPS < depth {
                if short.is_none() {
                    short = Some(f);
                }
                continue;
            }
            let better = match &best {
                None => true,
                Some(b) => {
                    let (fk, bk) = (key(&f), key(b));
                    if fk != bk {
                        fk < bk
                    } else {
                        f.tool.tool.flute_length < b.tool.tool.flute_length - EPS
                    }
                }
            };
            if better {
                best = Some(f);
            }
        }
    }
    let size = format!(
        "M{}x{}{}",
        number_words(major),
        number_words(pitch),
        if left_hand { " LH" } else { "" }
    );
    match best {
        Some(f) => json!({
            "pick": found_json(&f, depth),
            "message": format!("{} taps them ({} {}).", where_words(&f), size, f.tool.tool.name),
        }),
        None => json!({
            "make": {"diameter": major, "pitch": pitch, "left_hand": left_hand,
                     "flute_length": (depth + 2.0 * pitch).ceil()},
            "message": match short {
                Some(s) => format!(
                    "{}'s {} mm flutes are shorter than the {} mm thread: an {size} tap is made to the holes (check it).",
                    where_words(&s),
                    number_words(s.tool.tool.flute_length),
                    number_words(depth)
                ),
                None => format!(
                    "No {size} cutting tap in the places searched: one is made to the holes (check it)."
                ),
            },
        }),
    }
}

/// The `cam_hole_plan` query's asks (Make Hole Operations…, HR2): the
/// diameters taken (a Drill panel's Diameter Range), HR1's search, Spot +
/// Drill (`spot`, on when left out) and the Spot Diameter (the smallest
/// drill's when left out), the groups unticked, and the tools chosen.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HolePlanAsk {
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub tool_search: Option<ToolSearch>,
    #[serde(default)]
    pub spot: Option<bool>,
    #[serde(default)]
    pub spot_diameter: Option<f64>,
    #[serde(default)]
    pub skip_groups: Vec<usize>,
    #[serde(default)]
    pub tools: Vec<GroupTool>,
    #[serde(default)]
    pub spot_tool: Option<u32>,
    /// Tap the tapped groups after their drills (H7a; on when left out).
    #[serde(default)]
    pub tap: Option<bool>,
    /// How far a tap keeps above a blind hole's bottom (mm). Left out: at least
    /// three pitches above the last of the
    /// hole's full width, as a rigid tap runs on past its Bottom
    /// (mitcad#6477). Through holes are tapped to their bottom.
    #[serde(default)]
    pub tap_clearance: Option<f64>,
    /// The material a made tool's speeds are for when the setup has none
    /// (the user's made default Stock Material); the
    /// setup itself is not changed. As a setup's `stock_material`; From Body
    /// says nothing here.
    #[serde(default)]
    pub material: Option<crate::cam::StockMaterial>,
}

/// A group's tool chosen in Make Hole Operations (a machine tool number):
/// a drill, or an end mill, which bores the group (a Helical Bore,
/// mitcad#6014).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupTool {
    pub group: usize,
    pub tool: u32,
}

/// The places of a setup's drilling: its tools, its machine's others, the
/// machine's crib and the user's standard libraries (`project` too, when
/// the design is in one).
pub fn places(
    machine: Option<&crate::cam::CamMachine>,
    used: &[u32],
    project: Option<&Path>,
) -> Vec<Place> {
    let mut places = Vec::new();
    let tools: Vec<CamTool> = machine.map(|m| m.tools.tools.clone()).unwrap_or_default();
    let of = |tools: Vec<CamTool>| -> Vec<PlaceTool> {
        tools
            .into_iter()
            .map(|tool| PlaceTool {
                tool,
                library_tool: None,
            })
            .collect()
    };
    places.push(Place {
        key: "setup".to_owned(),
        name: "this setup".to_owned(),
        tools: of(tools
            .iter()
            .filter(|t| used.contains(&t.number))
            .cloned()
            .collect()),
    });
    places.push(Place {
        key: "machine".to_owned(),
        name: "the machine".to_owned(),
        tools: of(tools
            .iter()
            .filter(|t| !used.contains(&t.number))
            .cloned()
            .collect()),
    });
    if let Some(machine) = machine {
        let crib: Vec<CamTool> = CamLibrary::ALL
            .iter()
            .filter_map(|&kind| {
                library::library_folder(kind, project)
                    .ok()
                    .map(|f| (kind, f))
            })
            .flat_map(|(kind, folder)| library::read_library(kind, &folder).0)
            .find(|m| m.id == machine.id)
            .map(|m| m.tools.tools)
            .unwrap_or_default();
        places.push(Place {
            key: "crib".to_owned(),
            name: "the crib".to_owned(),
            tools: of(crib),
        });
    }
    for kind in CamLibrary::ALL {
        let Ok(folder) = library::library_folder(kind, project) else {
            continue;
        };
        for lib in tl::read_tool_libraries(kind, &folder).0 {
            places.push(Place {
                key: format!("{}/{}", kind.id(), lib.id),
                name: lib.name.clone(),
                tools: lib
                    .tools
                    .iter()
                    .map(|t| PlaceTool {
                        tool: t.tool.clone(),
                        library_tool: Some(t.id.clone()),
                    })
                    .collect(),
            });
        }
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drill(number: u32, d: f64, flutes: f64) -> PlaceTool {
        let tool: CamTool = serde_json::from_value(json!({
            "number": number,
            "name": format!("{d} drill"),
            "shape": {"kind": "drill", "point_angle": 118.0},
            "diameter": d,
            "flute_length": flutes,
            "length": flutes + 20.0,
        }))
        .unwrap();
        PlaceTool {
            tool,
            library_tool: None,
        }
    }

    fn place(key: &str, tools: Vec<PlaceTool>) -> Place {
        Place {
            key: key.to_owned(),
            name: key.to_owned(),
            tools,
        }
    }

    fn hole(d: f64, depth: f64, threaded: bool) -> DrilledHole {
        DrilledHole {
            diameter: d,
            depth,
            point_below: true,
            through: false,
            tap_drill: threaded.then_some(d),
            thread: threaded.then(|| "M6x1".to_owned()),
        }
    }

    #[test]
    fn the_largest_drill_in_range_wins_and_a_larger_one_is_named() {
        let places = vec![
            place("setup", vec![drill(3, 5.9, 40.0)]),
            place("machine", vec![drill(5, 6.0, 40.0), drill(7, 6.5, 40.0)]),
        ];
        let a = suggest(
            &vec![hole(6.0, 10.0, false); 4],
            &places,
            &ToolSearch::default(),
            0.0,
        );
        assert_eq!(a["pick"]["number"], 5, "{a}");
        assert_eq!(a["also"]["number"], 7, "{a}");
        assert!(a.get("oversize").is_none(), "{a}");
        assert_eq!(
            a["message"],
            "T5 Ø6 drill for the 4 Ø6 holes. Also a Ø6.5 drill: T7."
        );
    }

    #[test]
    fn a_larger_drill_is_picked_and_flagged_only_without_one_in_range() {
        let places = vec![place(
            "machine",
            vec![drill(7, 6.5, 40.0), drill(8, 6.6, 40.0)],
        )];
        let a = suggest(
            &[hole(6.0, 10.0, false)],
            &places,
            &ToolSearch::default(),
            0.0,
        );
        assert_eq!(a["pick"]["number"], 7, "{a}");
        assert_eq!(a["oversize"], 0.5, "{a}");
        // Never for a tapped hole: its drill is the tap's.
        let a = suggest(
            &[hole(6.0, 10.0, true)],
            &places,
            &ToolSearch::default(),
            0.0,
        );
        assert!(a.get("pick").is_none(), "{a}");
        assert_eq!(a["make"]["diameter"], 6.0, "{a}");
        // Nor past Larger by up to.
        let search = ToolSearch {
            larger: Some(0.4),
            ..ToolSearch::default()
        };
        let a = suggest(&[hole(6.0, 10.0, false)], &places, &search, 0.0);
        assert!(a.get("pick").is_none(), "{a}");
    }

    #[test]
    fn its_flutes_reach_the_point_and_the_break_through() {
        // 6 mm, 118°: a 1.80 mm point; 20 deep + 1 through = 22.8 mm.
        let places = vec![place(
            "machine",
            vec![drill(5, 6.0, 22.0), drill(6, 6.0, 30.0)],
        )];
        let through = DrilledHole {
            diameter: 6.0,
            depth: 20.0,
            point_below: true,
            through: true,
            tap_drill: None,
            thread: None,
        };
        let a = suggest(
            std::slice::from_ref(&through),
            &places,
            &ToolSearch::default(),
            1.0,
        );
        assert_eq!(a["pick"]["number"], 6, "{a}");
        let places = vec![place("machine", vec![drill(5, 6.0, 22.0)])];
        let a = suggest(&[through], &places, &ToolSearch::default(), 1.0);
        assert!(a.get("pick").is_none(), "{a}");
        assert_eq!(a["short"]["number"], 5, "{a}");
        assert_eq!(
            a["message"],
            "No Ø6 drill long enough: the hole needs 22.803 mm of flute, T5 has 22 mm."
        );
    }

    #[test]
    fn the_setup_tool_comes_first_then_the_shortest_and_skipped_places_are_not_searched() {
        let places = vec![
            place("setup", vec![drill(3, 6.0, 60.0)]),
            place("machine", vec![drill(5, 6.0, 30.0), drill(9, 6.0, 25.0)]),
        ];
        let a = suggest(
            &[hole(6.0, 10.0, false)],
            &places,
            &ToolSearch::default(),
            0.0,
        );
        assert_eq!(a["pick"]["number"], 3, "{a}");
        let search = ToolSearch {
            skip: vec!["setup".to_owned()],
            ..ToolSearch::default()
        };
        let a = suggest(&[hole(6.0, 10.0, false)], &places, &search, 0.0);
        assert_eq!(a["pick"]["number"], 9, "{a}");
        assert_eq!(a["sources"][0]["searched"], false, "{a}");
    }

    #[test]
    fn a_tapped_hole_takes_the_tap_drill_closest_to_major_less_pitch() {
        // An M8x1.25 modelled at its minor 6.647: the tap drill 6.75; the
        // 6.8 is the closest, the 6.6 and 7 are not taken.
        let places = vec![place(
            "machine",
            vec![
                drill(6, 6.6, 40.0),
                drill(7, 6.8, 40.0),
                drill(8, 7.0, 40.0),
            ],
        )];
        let m8 = DrilledHole {
            diameter: 6.647,
            depth: 12.0,
            point_below: true,
            through: false,
            tap_drill: Some(6.75),
            thread: Some("M8x1.25".to_owned()),
        };
        let words = "T7 Ø6.8 drill for the 2 M8x1.25 holes (tap drill Ø6.75).";
        let a = suggest(&[m8.clone(), m8], &places, &ToolSearch::default(), 0.0);
        assert_eq!(a["pick"]["number"], 7, "{a}");
        assert!(
            a.get("oversize").is_none() && a.get("also").is_none(),
            "{a}"
        );
        assert_eq!(a["message"], words);
    }

    fn spot_drill(number: u32, d: f64, flutes: f64) -> PlaceTool {
        let tool: CamTool = serde_json::from_value(json!({
            "number": number,
            "name": format!("{d} spot drill"),
            "shape": {"kind": "spot_drill", "point_angle": 90.0},
            "diameter": d,
            "flute_length": flutes,
            "length": flutes + 20.0,
        }))
        .unwrap();
        PlaceTool {
            tool,
            library_tool: None,
        }
    }

    /// mitcad#5406: a spot's flutes reach from the stock top, `above` the
    /// holes' top; a tool at hand too short is passed over and named.
    #[test]
    fn a_spot_tool_reaches_from_the_stock_top() {
        let places = vec![
            place("machine", vec![spot_drill(4, 6.0, 3.0)]),
            place("user/shop", vec![spot_drill(1, 8.0, 6.0)]),
        ];
        // Flush with the stock top: the cone's 2.5 mm, as before.
        let a = spot_pick(&places, &ToolSearch::default(), 5.0, 0.0);
        assert_eq!(a["pick"]["number"], 4, "{a}");
        assert_eq!(a["pick"]["flute_needed"], 2.5, "{a}");
        assert!(a.get("short").is_none() && a.get("stock_above").is_none());
        // 1 mm under it: 3.5 mm, the library's spot drill.
        let a = spot_pick(&places, &ToolSearch::default(), 5.0, 1.0);
        assert_eq!(a["pick"]["from"], "user/shop", "{a}");
        assert_eq!(a["pick"]["flute_needed"], 3.5, "{a}");
        assert_eq!(a["depth"], 2.5, "{a}");
        assert_eq!(a["short"]["number"], 4, "{a}");
        assert_eq!(a["stock_above"], 1.0, "{a}");
        assert!(
            a["message"].as_str().unwrap().ends_with(
                " Not T4: T4 has 3 mm of flute, the spot needs 3.5 mm from the stock top, 1 mm over the holes' top."
            ),
            "{a}"
        );
        // None long enough: no pick, the flutes one made needs.
        let a = spot_pick(&places[..1], &ToolSearch::default(), 5.0, 1.0);
        assert!(a.get("pick").is_none(), "{a}");
        assert_eq!(a["make"]["flute_length"], 3.5, "{a}");
        assert_eq!(
            a["message"],
            "No spot drill or chamfer mill with flutes long enough for a Ø5 spot: T4 has 3 mm of flute, the spot needs 3.5 mm from the stock top, 1 mm over the holes' top."
        );
        // A chamfer mill's flat tip takes off its depth: (4.5 - 0.5) / 2.
        let mill: CamTool = serde_json::from_value(json!({
            "number": 8, "name": "10 mm chamfer mill",
            "shape": {"kind": "chamfer", "angle": 90.0, "tip_diameter": 0.5},
            "diameter": 10.0, "flute_length": 10.0, "length": 50.0,
        }))
        .unwrap();
        assert!((spot_depth(&mill, 4.5).unwrap() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn holes_of_several_diameters_get_no_tool() {
        let places = vec![place("machine", vec![drill(5, 6.0, 40.0)])];
        let a = suggest(
            &[hole(6.0, 10.0, false), hole(8.0, 10.0, false)],
            &places,
            &ToolSearch::default(),
            0.0,
        );
        assert!(a.get("pick").is_none(), "{a}");
        assert_eq!(a["diameters"], json!([6.0, 8.0]), "{a}");
    }
}
