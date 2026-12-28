// SPDX-License-Identifier: MIT
//! A milling tool's outline as a revolved profile: points `[r, h]` from
//! the tip up (`r` from the axis, `h` above the tip, millimetres), starting
//! at the axis at the tip and ending on the axis at the stick-out: the
//! cutting end, the neck when the tool has one, then the shank. A router
//! bit's cutting end is its bit's cutting edge (`RouterBit::envelope`).
//!
//! What the tool editor draws, and later what the holder collision check
//! reads. The simulation and today's collision check do not read it yet.
//! The holder above it: [`CamTool::library_holder`] (TL6a).

use serde_json::{Value, json};

use super::{CamTool, TaperTip, ToolKind, engine};
use engine::turning::{
    Hand, InsertGeometry, OutlineHolder, ToolOutline, TypedInsert, grooving_outline, parse_insert,
    parse_lathe_code, threading_outline,
};

/// A thickness for an insert without a code (mm): the common 04 (4.76).
const INSERT_THICKNESS: f64 = 4.76;

/// Segments of a quarter circle.
const ARC_STEPS: usize = 8;

/// Points of a circle's arc round `(cr, ch)` of radius `radius` from
/// `from` to `to` degrees (0 = along +r, 90 = along +h), the first left out.
fn arc(out: &mut Vec<[f64; 2]>, cr: f64, ch: f64, radius: f64, from: f64, to: f64) {
    let steps = ((to - from).abs() / 90.0 * ARC_STEPS as f64)
        .ceil()
        .max(1.0) as usize;
    for i in 1..=steps {
        let a = (from + (to - from) * i as f64 / steps as f64).to_radians();
        out.push([cr + radius * a.cos(), ch + radius * a.sin()]);
    }
}

/// A cone from a tip of radius `tip` at the angle (included, degrees) up
/// to radius `r`, then straight up to `top`.
fn cone(out: &mut Vec<[f64; 2]>, tip: f64, angle: f64, r: f64, top: f64) {
    let half = (angle.clamp(1.0, 179.0) / 2.0).to_radians();
    if tip > 0.0 {
        out.push([tip, 0.0]);
    }
    let h = (r - tip).max(0.0) / half.tan();
    if h < top {
        out.push([r, h]);
        out.push([r, top]);
    } else {
        out.push([tip + top * half.tan(), top]);
    }
}

/// Whether a code is a left-hand tool's: one MitCad reads
/// ([`parse_lathe_code`]), or, `by_maker`, a maker's own with capitals ending
/// in L before its first number (`GHDL 25-3`).
fn left_hand_code(code: &str, by_maker: bool) -> bool {
    if let Some(hand) = parse_lathe_code(code).and_then(|c| c.hand) {
        return hand == Hand::Left;
    }
    let code = code.trim_start();
    let letters = code.bytes().take_while(u8::is_ascii_uppercase).count();
    by_maker
        && letters >= 3
        && code.as_bytes()[letters - 1] == b'L'
        && code[letters..]
            .trim_start()
            .starts_with(|c: char| c.is_ascii_digit())
}

impl CamTool {
    /// The insert and holder of a grooving, parting or threading tool, for
    /// a picture ([`engine::turning::outline`]); none for other tools (a
    /// turning tool's or boring bar's is its [`InsertGeometry`]'s). These
    /// tools have no hand of their own: right hand, or left hand when the
    /// part number, else the name, starts with a left-hand holder's code (in
    /// a name one MitCad reads: `TOOL 5` is none).
    pub fn groove_or_thread_outline(&self) -> Option<ToolOutline> {
        let part_number = self
            .catalog
            .as_ref()
            .map(|c| c.part_number.as_str())
            .filter(|p| !p.trim().is_empty());
        let code = part_number.unwrap_or(&self.name);
        let holder = |inside| OutlineHolder {
            size: self.diameter,
            inside,
            left_hand: left_hand_code(code, part_number.is_some()),
        };
        match self.shape {
            ToolKind::Grooving {
                width,
                nose_radius,
                inside,
            } => Some(grooving_outline(
                width,
                nose_radius,
                self.flute_length,
                &holder(inside),
            )),
            ToolKind::Parting { width } => Some(grooving_outline(
                width,
                0.0,
                self.flute_length,
                &holder(false),
            )),
            ToolKind::Threading {
                angle,
                inside,
                tip_radius,
            } => Some(threading_outline(
                angle,
                tip_radius.unwrap_or(0.0),
                self.flute_length,
                &holder(inside),
            )),
            _ => None,
        }
    }

    /// The tool's revolved outline (module documentation); none for lathe
    /// tools.
    pub fn profile(&self) -> Option<Vec<[f64; 2]>> {
        if self.shape.is_turning() {
            return None;
        }
        let r = self.diameter / 2.0;
        let f = self.flute_length;
        let mut p = vec![[0.0, 0.0]];
        match self.shape {
            ToolKind::Flat | ToolKind::ThreadMill { .. } | ToolKind::BoringHead { .. } => {
                p.push([r, 0.0]);
                p.push([r, f]);
            }
            ToolKind::Ball => {
                arc(&mut p, 0.0, r, r, -90.0, 0.0);
                if f > r {
                    p.push([r, f]);
                }
            }
            ToolKind::Bull { corner_radius: c }
            | ToolKind::FaceMill { corner_radius: c }
            | ToolKind::SlotMill { corner_radius: c } => {
                p.push([r - c, 0.0]);
                if c > 0.0 {
                    arc(&mut p, r - c, c, c, -90.0, 0.0);
                }
                p.push([r, f]);
            }
            ToolKind::Drill { point_angle } | ToolKind::SpotDrill { point_angle } => {
                cone(&mut p, 0.0, point_angle, r, f);
            }
            ToolKind::Chamfer {
                angle,
                tip_diameter,
            }
            | ToolKind::Engraver {
                angle,
                tip_diameter,
            }
            | ToolKind::Countersink {
                angle,
                tip_diameter,
            } => cone(&mut p, tip_diameter / 2.0, angle, r, f),
            ToolKind::Tapered {
                taper_angle,
                tip,
                tip_diameter,
            } => {
                let t = taper_angle.to_radians();
                let rt = tip_diameter / 2.0;
                match tip {
                    TaperTip::Flat => {
                        if rt > 0.0 {
                            p.push([rt, 0.0]);
                        }
                    }
                    // The ball meets the taper where its side is at the
                    // taper's angle.
                    TaperTip::Ball => arc(&mut p, 0.0, rt, rt, -90.0, -taper_angle),
                }
                let [r0, h0] = *p.last().expect("starts at the tip");
                let top = (r0 + (f - h0) * t.tan()).min(r);
                p.push([top, f]);
                if top < r {
                    p.push([r, f]);
                }
            }
            ToolKind::DovetailMill { angle } => {
                p.push([r, 0.0]);
                p.push([(r - f / angle.to_radians().tan()).max(0.0), f]);
            }
            ToolKind::Lollipop => {
                // The ball up to where the neck (or shank) meets it.
                let stem = self
                    .neck
                    .map(|n| n.diameter / 2.0)
                    .or(self.shank_diameter.map(|d| d / 2.0))
                    .unwrap_or(r / 2.0)
                    .min(r);
                let meet = (stem / r).asin().to_degrees();
                arc(&mut p, 0.0, r, r, -90.0, 90.0 - meet);
            }
            ToolKind::Tap { pitch, .. } => {
                // A lead of two pitches from about the minor diameter.
                let minor = (r - 0.65 * pitch).max(r / 2.0);
                p.push([minor, 0.0]);
                p.push([r, (2.0 * pitch).min(f)]);
                p.push([r, f]);
            }
            ToolKind::Reamer => {
                let lead = 0.05 * r;
                p.push([r - lead, 0.0]);
                p.push([r, lead]);
                p.push([r, f]);
            }
            ToolKind::Counterbore {
                pilot_diameter,
                pilot_length,
            } => {
                p.push([pilot_diameter / 2.0, 0.0]);
                p.push([pilot_diameter / 2.0, pilot_length]);
                p.push([r, pilot_length]);
                p.push([r, pilot_length + f]);
            }
            ToolKind::Probe => {
                // The ball, then a stylus of a third of it.
                let stem = r / 3.0;
                let meet = (stem / r).asin().to_degrees();
                arc(&mut p, 0.0, r, r, -90.0, 90.0 - meet);
                p.push([stem, f]);
            }
            ToolKind::Router { ref bit } => {
                // The cutting edge, its arcs in steps.
                for segment in bit.envelope() {
                    let steps = if matches!(segment, engine::BitSegment::Arc { .. }) {
                        ARC_STEPS
                    } else {
                        1
                    };
                    if p.len() == 1 {
                        p.push(segment.start());
                    }
                    for i in 1..=steps {
                        p.push(segment.at(i as f64 / steps as f64));
                    }
                }
            }
            ToolKind::Turning { .. }
            | ToolKind::Boring { .. }
            | ToolKind::Grooving { .. }
            | ToolKind::Parting { .. }
            | ToolKind::Threading { .. } => return None,
        }
        let [_, mut h] = *p.last().expect("has the cutting end");
        if let Some(neck) = self.neck {
            p.push([neck.diameter / 2.0, h]);
            h += neck.length;
            p.push([neck.diameter / 2.0, h]);
        }
        let shank = self.shank_diameter.unwrap_or(self.diameter) / 2.0;
        let top = self.length.max(h);
        p.push([shank, h]);
        p.push([shank, top]);
        p.push([0.0, top]);
        p.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
        Some(p)
    }

    /// What Simulate's player draws for the tool (simulation S4a, the
    /// `cam_tool_bodies` query): a milling tool's outline with its holder
    /// of the holder library or, without one, `machine`'s spindle nose; a
    /// turning tool's or boring bar's insert and holder outlines with the
    /// insert's thickness (its code's, else 4.76 mm) and the holder's
    /// size; a grooving, parting or threading tool's the same way.
    pub fn body(&self, machine: &engine::Machine) -> Value {
        let tool = self;
        let (nose_radius, inside) = match tool.shape {
            ToolKind::Turning { nose_radius } => (nose_radius, false),
            ToolKind::Boring { nose_radius } => (nose_radius, true),
            _ if tool.shape.is_turning() => {
                return json!({
                    "kind": "turn",
                    "outline": tool.groove_or_thread_outline(),
                    "inside": tool.shape.cuts_in_bore(),
                    "thickness": INSERT_THICKNESS,
                    "holder_size": tool.diameter,
                });
            }
            _ => {
                let Some(profile) = tool.profile() else {
                    return Value::Null;
                };
                let holder = tool.library_holder().and_then(Result::ok);
                let nose = &machine.spindle;
                let spindle = (holder.is_none()
                    && nose.nose_diameter > 0.0
                    && nose.nose_length > 0.0)
                    .then(|| json!({"diameter": nose.nose_diameter, "length": nose.nose_length}));
                return json!({
                    "kind": "mill",
                    "profile": profile,
                    "flute_length": tool.flute_length,
                    "stick_out": tool.length,
                    "holder": holder,
                    "spindle": spindle,
                });
            }
        };
        let geometry = match &tool.insert {
            Some(g) => g.clone(),
            None => match InsertGeometry::read("", "", TypedInsert::default()) {
                Ok(read) => read.geometry,
                Err(_) => return Value::Null,
            },
        };
        let thickness = parse_insert(&geometry.insert).map_or(INSERT_THICKNESS, |i| i.thickness);
        json!({
            "kind": "turn",
            "outline": geometry.outline(nose_radius, inside, tool.diameter),
            "inside": inside,
            "thickness": thickness,
            "holder_size": tool.diameter,
        })
    }

    /// The holder of the holder library its `holder` names (TL6a,
    /// [`engine::holder::library_holder`]): none for a lathe tool, a tool
    /// without a holder or one named in other words; refused in words when
    /// the name starts with a taper of the library but makes no holder.
    pub fn library_holder(&self) -> Option<Result<engine::holder::Holder, String>> {
        if self.shape.is_turning() {
            return None;
        }
        self.holder
            .as_deref()
            .and_then(engine::holder::library_holder)
    }

    /// What the tool editor says about the holder: a shank the library
    /// holder does not grip, or a holder that is not in the library (the
    /// simulation then draws the machine's spindle nose); none when it
    /// fits or there is none.
    pub fn holder_note(&self) -> Option<String> {
        match self.library_holder() {
            Some(Ok(holder)) => holder.fit(self.shank_diameter.unwrap_or(self.diameter)),
            Some(Err(why)) => Some(why),
            None => self
                .holder
                .as_deref()
                .filter(|h| !h.trim().is_empty() && !self.shape.is_turning())
                .map(|h| {
                    format!(
                        "{h} is not in the holder library: the simulation draws the machine's spindle nose above the tool."
                    )
                }),
        }
    }
}

#[cfg(test)]
#[path = "tool_profile_tests.rs"]
mod tool_profile_tests;
