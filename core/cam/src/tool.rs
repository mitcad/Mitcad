// SPDX-License-Identifier: MIT
//! Cutting tools and the tool library (docs/cam.md, "Tools").

use serde::{Deserialize, Serialize};

/// The shape of a tool's cutting end.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolShape {
    /// A flat end mill (square end).
    FlatEndMill,
    /// A ball end mill: the end is a half sphere of the tool's radius.
    BallEndMill,
    /// A bull nose end mill: a flat end with rounded corners.
    BullNose { corner_radius: f64 },
    /// A twist drill with its point's included angle (degrees).
    Drill { point_angle: f64 },
    /// A V-bit (engraving, chamfers) with its included angle (degrees) and
    /// the diameter of its flat tip (0 for a sharp point).
    VBit { angle: f64, tip_diameter: f64 },
    /// A shaped woodworking router bit (mitcad#2604, step 7): its cutter
    /// seen from below (`RouterBit::heights_below`, the last sample at the
    /// tool's radius). Only the Router Edge operation cuts with it.
    Router {
        below: [f32; crate::router::BELOW_SAMPLES],
    },
    /// A lollipop mill: a ball of the tool's diameter on a narrower neck.
    /// Only a Deburr cuts with it, from below.
    Lollipop { stem: Stem },
    /// A dovetail or back chamfer cutter: widest at its flat end, its side
    /// at `angle` to that end (degrees), the flute length the head's
    /// height. Only a Deburr cuts with it, from below.
    Dovetail { angle: f64, stem: Stem },
}

/// What is above an undercut tool's head (mm): a neck from the head up,
/// then the shank.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stem {
    pub neck_diameter: f64,
    pub neck_length: f64,
    pub shank_diameter: f64,
}

/// The head of an undercut tool and what is above it, as radii and heights
/// over the tip (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Undercut {
    /// The head's largest radius.
    pub radius: f64,
    /// Where the neck starts, its radius, and where the shank starts.
    pub neck_from: f64,
    pub neck: f64,
    pub shank_from: f64,
    pub shank: f64,
    /// The side's angle to the flat end (radians); none, a ball.
    pub side: Option<f64>,
}

impl Undercut {
    /// How far over the tip the head and what is above it reach at `r`
    /// from the axis: without end over the neck.
    pub fn top(&self, r: f64) -> f64 {
        if r <= self.neck {
            return f64::INFINITY;
        }
        match self.side {
            None => {
                let r = r.min(self.radius);
                self.radius + (self.radius * self.radius - r * r).max(0.0).sqrt()
            }
            Some(side) => ((self.radius - r).max(0.0) * side.tan()).min(self.neck_from),
        }
    }
}

impl ToolShape {
    /// Whether the end cuts a flat floor across the tool's full diameter
    /// less its corner radius, which the 2.5-axis wall operations assume.
    pub fn flat_bottom(&self) -> bool {
        matches!(self, ToolShape::FlatEndMill | ToolShape::BullNose { .. })
    }
}

/// Speeds and feeds of a tool or an operation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cutting {
    /// Spindle speed (rpm).
    pub spindle_rpm: f64,
    /// Cutting feed (mm/min).
    pub feed: f64,
    /// Feed of plunges, and of ramps and helixes without a ramp feed
    /// (mm/min).
    pub plunge_feed: f64,
    /// Ramp Feedrate: the feed of ramps and helixes going down into the
    /// material (mm/min); left out, the plunge feed (inputs from before
    /// it unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp_feed: Option<f64>,
}

impl Cutting {
    pub fn validate(&self) -> Result<(), String> {
        if !(self.spindle_rpm.is_finite() && self.spindle_rpm >= 0.0) {
            return Err("The spindle speed must be zero or more.".into());
        }
        if !(self.feed.is_finite() && self.feed > 0.0) {
            return Err("The feed must be more than zero.".into());
        }
        if !(self.plunge_feed.is_finite() && self.plunge_feed > 0.0) {
            return Err("The plunge feed must be more than zero.".into());
        }
        if self.ramp_feed.is_some_and(|f| !(f.is_finite() && f > 0.0)) {
            return Err("The ramp feed must be more than zero.".into());
        }
        Ok(())
    }

    /// The feeds of entries: straight down, and down a ramp or a helix.
    pub fn entry_feeds(&self) -> EntryFeeds {
        EntryFeeds {
            plunge: self.plunge_feed,
            ramp: self.ramp_feed.unwrap_or(self.plunge_feed),
        }
    }
}

/// The feeds of a way down into the material (mm/min).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntryFeeds {
    /// Straight down.
    pub plunge: f64,
    /// Down a ramp or round a helix.
    pub ramp: f64,
}

impl EntryFeeds {
    /// One feed for both.
    pub fn same(feed: f64) -> EntryFeeds {
        EntryFeeds {
            plunge: feed,
            ramp: feed,
        }
    }
}

/// A cutting tool as the controller's tool table knows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    /// The tool number (`T`); also its slot in a tool changer.
    pub number: u32,
    pub name: String,
    pub shape: ToolShape,
    /// Cutting diameter (mm).
    pub diameter: f64,
    /// Length of the flutes (mm): the deepest cut in one pass.
    pub flute_length: f64,
    /// Stick-out from the holder or collet to the tip (mm), for the
    /// collision checks and the tool length.
    pub length: f64,
    #[serde(default = "two")]
    pub flutes: u32,
    /// Default speeds and feeds for operations that use the tool.
    #[serde(default)]
    pub cutting: Option<Cutting>,
    /// The neck and the shank above the flutes, for the checks; none: as
    /// wide as the cutter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shank: Option<Shank>,
}

/// What a tool is above its flutes, up to the holder.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shank {
    /// The shank's diameter (mm).
    pub diameter: f64,
    /// A neck between the flutes and the shank: its diameter and length
    /// (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neck: Option<[f64; 2]>,
}

fn two() -> u32 {
    2
}

impl Tool {
    /// A flat end mill with the usual proportions: flutes three times the
    /// diameter, stick-out a little longer.
    pub fn flat_end_mill(number: u32, diameter: f64) -> Tool {
        Tool {
            number,
            name: format!("{} mm flat end mill", fmt_mm(diameter)),
            shape: ToolShape::FlatEndMill,
            diameter,
            flute_length: diameter * 3.0,
            length: diameter * 3.0 + 5.0,
            flutes: 2,
            cutting: None,
            shank: None,
        }
    }

    pub fn radius(&self) -> f64 {
        self.diameter / 2.0
    }

    /// The cylinders above the flutes up to the holder, the lowest first:
    /// each its lower and upper end over the tip and its radius (mm).
    pub fn above_flutes(&self) -> Vec<[f64; 3]> {
        let length = self.length.max(0.0);
        if let Some(u) = self.undercut() {
            let (neck, shank) = (u.neck_from.min(length), u.shank_from.min(length));
            let mut out = vec![[neck, shank, u.neck], [shank, length, u.shank]];
            out.retain(|c| c[1] > c[0] + 1e-9);
            return out;
        }
        let mut from = self.flute_length.clamp(0.0, length);
        let mut out = Vec::new();
        if let Some([diameter, long]) = self.shank.and_then(|s| s.neck) {
            let to = (from + long.max(0.0)).min(length);
            out.push([from, to, diameter / 2.0]);
            from = to;
        }
        let diameter = self.shank.map_or(self.diameter, |s| s.diameter);
        out.push([from, length, diameter / 2.0]);
        out.retain(|c| c[1] > c[0] + 1e-9 && c[2] > 0.0);
        out
    }

    /// A shank wider than the cutter: its radius and how far its lower end
    /// is over the tip (mm).
    pub fn wide_shank(&self) -> Option<[f64; 2]> {
        self.above_flutes()
            .into_iter()
            .find(|c| c[2] > self.radius() + 1e-6)
            .map(|[from, _, radius]| [radius, from])
    }

    /// The head and the stem of an undercut tool; none for the others.
    pub fn undercut(&self) -> Option<Undercut> {
        let radius = self.radius();
        let (stem, side, neck_from) = match self.shape {
            ToolShape::Lollipop { stem } => {
                let neck = (stem.neck_diameter / 2.0).clamp(0.0, radius);
                // The ball goes up to where the neck meets it.
                let meets = radius + (radius * radius - neck * neck).max(0.0).sqrt();
                (stem, None, meets)
            }
            ToolShape::Dovetail { angle, stem } => {
                (stem, Some(angle.to_radians()), self.flute_length)
            }
            _ => return None,
        };
        Some(Undercut {
            radius,
            neck_from,
            neck: stem.neck_diameter / 2.0,
            shank_from: neck_from + stem.neck_length,
            shank: stem.shank_diameter / 2.0,
            side,
        })
    }

    /// The width across which the end cuts a flat floor (mm): the
    /// diameter of a flat end mill, a bull nose's diameter less twice its
    /// corner radius, a V-bit's tip; zero for a ball end mill and a drill
    /// (mitcad#2591).
    pub fn flat_width(&self) -> f64 {
        match self.shape {
            ToolShape::FlatEndMill => self.diameter,
            ToolShape::BullNose { corner_radius } => (self.diameter - 2.0 * corner_radius).max(0.0),
            ToolShape::VBit { tip_diameter, .. } => tip_diameter.clamp(0.0, self.diameter),
            ToolShape::BallEndMill | ToolShape::Drill { .. } | ToolShape::Lollipop { .. } => 0.0,
            ToolShape::Dovetail { .. } => self.diameter,
            // Across the samples level with the tip.
            ToolShape::Router { below } => {
                let flat = below.iter().take_while(|h| **h <= 1e-9).count();
                if flat == 0 {
                    0.0
                } else {
                    self.diameter * (flat - 1) as f64 / (below.len() - 1) as f64
                }
            }
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(self.diameter.is_finite() && self.diameter > 0.0) {
            return Err(format!("Tool {} has no diameter.", self.number));
        }
        if !(self.flute_length.is_finite() && self.flute_length > 0.0) {
            return Err(format!("Tool {} has no flute length.", self.number));
        }
        if !(self.length.is_finite() && self.length >= self.flute_length) {
            return Err(format!(
                "Tool {} sticks out less than its flutes are long.",
                self.number
            ));
        }
        if let ToolShape::BullNose { corner_radius } = self.shape
            && !(corner_radius > 0.0 && corner_radius <= self.radius())
        {
            return Err(format!(
                "Tool {}'s corner radius must be within its radius.",
                self.number
            ));
        }
        if let ToolShape::Dovetail { angle, .. } = self.shape
            && !(angle > 0.0 && angle < 90.0)
        {
            return Err(format!(
                "Tool {}'s dovetail angle must be between 0 and 90 degrees.",
                self.number
            ));
        }
        if let ToolShape::Lollipop { stem } | ToolShape::Dovetail { stem, .. } = self.shape {
            let positive = |v: f64| v.is_finite() && v > 0.0;
            if !(positive(stem.neck_diameter) && stem.neck_diameter < self.diameter) {
                return Err(format!(
                    "Tool {}'s neck must be narrower than its head.",
                    self.number
                ));
            }
            if !(positive(stem.neck_length) && positive(stem.shank_diameter)) {
                return Err(format!(
                    "Tool {}'s neck needs a length and its shank a diameter.",
                    self.number
                ));
            }
        }
        Ok(())
    }
}

/// A number in millimetres without trailing zeros (for names).
pub(crate) fn fmt_mm(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

/// The tools of a machine or a project, by number.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolLibrary {
    pub tools: Vec<Tool>,
}

impl ToolLibrary {
    pub fn get(&self, number: u32) -> Option<&Tool> {
        self.tools.iter().find(|t| t.number == number)
    }

    /// Adds a tool or replaces the one with its number.
    pub fn put(&mut self, tool: Tool) {
        match self.tools.iter_mut().find(|t| t.number == tool.number) {
            Some(t) => *t = tool,
            None => {
                self.tools.push(tool);
                self.tools.sort_by_key(|t| t.number);
            }
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        for (i, t) in self.tools.iter().enumerate() {
            t.validate()?;
            if self.tools[..i].iter().any(|o| o.number == t.number) {
                return Err(format!("Two tools have the number {}.", t.number));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_puts_and_replaces_by_number() {
        let mut lib = ToolLibrary::default();
        lib.put(Tool::flat_end_mill(3, 6.0));
        lib.put(Tool::flat_end_mill(1, 3.175));
        lib.put(Tool::flat_end_mill(3, 8.0));
        assert_eq!(
            lib.tools.iter().map(|t| t.number).collect::<Vec<_>>(),
            vec![1, 3]
        );
        assert_eq!(lib.get(3).unwrap().diameter, 8.0);
        assert_eq!(lib.get(1).unwrap().name, "3.175 mm flat end mill");
        assert!(lib.validate().is_ok());
    }

    #[test]
    fn tool_json_round_trips() {
        let mut t = Tool::flat_end_mill(2, 6.0);
        t.shape = ToolShape::BullNose { corner_radius: 0.5 };
        t.cutting = Some(Cutting {
            spindle_rpm: 18000.0,
            feed: 1200.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        });
        let json = serde_json::to_string(&t).unwrap();
        assert!(json.contains("\"kind\":\"bull_nose\""));
        let back: Tool = serde_json::from_str(&json).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn validation_names_the_tool() {
        let mut t = Tool::flat_end_mill(4, 6.0);
        t.diameter = 0.0;
        assert_eq!(t.validate().unwrap_err(), "Tool 4 has no diameter.");
        let mut b = Tool::flat_end_mill(5, 6.0);
        b.shape = ToolShape::BullNose { corner_radius: 4.0 };
        assert!(b.validate().is_err());
    }

    #[test]
    fn the_neck_and_the_shank_are_above_the_flutes() {
        let mut t = Tool::flat_end_mill(1, 2.0);
        (t.flute_length, t.length) = (4.0, 40.0);
        assert_eq!(t.above_flutes(), [[4.0, 40.0, 1.0]]);
        assert_eq!(t.wide_shank(), None);
        t.shank = Some(Shank {
            diameter: 6.0,
            neck: Some([1.8, 10.0]),
        });
        assert_eq!(t.above_flutes(), [[4.0, 14.0, 0.9], [14.0, 40.0, 3.0]]);
        assert_eq!(t.wide_shank(), Some([3.0, 14.0]));
    }

    #[test]
    fn flat_width_is_the_diameter_less_the_corners() {
        let mut t = Tool::flat_end_mill(1, 6.0);
        assert_eq!(t.flat_width(), 6.0);
        t.shape = ToolShape::BullNose { corner_radius: 1.0 };
        assert_eq!(t.flat_width(), 4.0);
        t.shape = ToolShape::BullNose { corner_radius: 3.0 };
        assert_eq!(t.flat_width(), 0.0);
        t.shape = ToolShape::BallEndMill;
        assert_eq!(t.flat_width(), 0.0);
    }
}
