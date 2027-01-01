// SPDX-License-Identifier: MIT
//! A blower (mitcad#8138): the radial wheel, its blades plates bent round
//! the shaft between a back plate and an optional shroud, and the spiral
//! housing it turns in, with its lid.
//!
//! **The blades.** Between a blade's middle line and the circle through a
//! point of it lies the angle β, which goes evenly with the radius from the
//! inlet's to the outlet's. Going out by `dr` the line so runs back by
//! `cot β / r · dr` about the shaft. Its two sides lie half the thickness off
//! it, square to it.
//!
//! **The spiral** begins at the tongue, `tongue_gap` outside the wheel, and
//! goes out evenly by `growth` in one turn, the way the wheel turns. There
//! the outlet leaves it straight on, over the tongue, which is as thick as
//! the wall. In the plane of the spiral `u` is the way the outlet blows and
//! `v` outward at the tongue.

use std::f64::consts::{PI, TAU};

use super::definition::{FanScroll, FanWheel};
use super::rotor::{Hub, REACH};
use super::solids::{Loop, Maker, along, curve, left, line, polygon, reversed, way};
use super::{FanDef, above_zero, whole};
use crate::features::propeller::blade::MAX_BLADES;
use crate::kernel::Kernel;
use crate::notice::said;

/// The angles a blade may stand at to the circle about the shaft, degrees.
const FLATTEST: f64 = 5.0;

/// The steps the angle is added up in from the inlet out.
const SUMMED: u32 = 64;

/// How far a blade's line turns in one cubic, radians.
const TURN: f64 = 0.15;

const TOUCHES: &str = "the wheel touches its housing: make the gaps or the outlet's width larger, \
                       or the wheel narrower";

/// A radial wheel with its values checked. Its back lies at 0.
pub(super) struct Wheel {
    pub(super) hub: Hub,
    /// Where the blades begin and the wheel's radius.
    pub(super) inner: f64,
    pub(super) outer: f64,
    /// How wide the blades are there.
    widths: [f64; 2],
    /// Their angles there, radians.
    angles: [f64; 2],
    pub(super) count: u32,
    thickness: f64,
    plate: f64,
    shroud: Option<f64>,
    /// Where splitters begin.
    splitters: Option<f64>,
    hand: f64,
}

impl Wheel {
    pub(super) fn new(values: &FanDef<f64>, given: &FanWheel<f64>) -> Result<Self, String> {
        let hub = Hub::new(values)?;
        let outer = 0.5
            * above_zero(
                values.diameter,
                "the wheel's diameter must be greater than zero",
            )?;
        let inner = 0.5
            * above_zero(
                given.inlet_diameter,
                "the wheel's inlet diameter must be greater than zero",
            )?;
        if inner >= 0.98 * outer {
            return Err(
                "the wheel's inlet leaves no room for the blades: use a smaller inlet or a larger \
                 diameter"
                    .to_owned(),
            );
        }
        if hub.radius >= inner {
            return Err(
                "the hub is as large as the wheel's inlet: use a smaller hub or a larger inlet"
                    .to_owned(),
            );
        }
        let widths = [
            above_zero(
                given.inlet_width,
                "the wheel's inlet width must be greater than zero",
            )?,
            above_zero(
                given.outlet_width,
                "the wheel's outlet width must be greater than zero",
            )?,
        ];
        let thickness = above_zero(
            given.blade_thickness,
            "the blades' thickness must be greater than zero",
        )?;
        let plate = above_zero(
            given.back_plate,
            "the back plate's thickness must be greater than zero",
        )?;
        if hub.span[1] <= plate {
            return Err("the hub must be longer than the back plate is thick".to_owned());
        }
        let shroud = match given.shroud {
            Some(shroud) => Some(above_zero(
                shroud,
                "the shroud's thickness must be greater than zero: leave it out for none",
            )?),
            None => None,
        };
        let angles = [given.inlet_angle, given.outlet_angle];
        let flattest = FLATTEST.to_radians();
        if !angles
            .iter()
            .all(|angle| (flattest..=PI - flattest).contains(angle))
        {
            return Err(format!(
                "the blades' angles to the circle must be from {FLATTEST} to {} degrees",
                180.0 - FLATTEST
            ));
        }
        let count = whole(values.count, 1, MAX_BLADES, "the number of blades")?;
        let splitters = match given.splitter_ratio {
            Some(ratio) if ratio > 0.0 && ratio < 0.95 => Some(inner + ratio * (outer - inner)),
            Some(_) => {
                return Err(
                    "the splitter blades begin between the wheel's inlet and 95 % of the way out"
                        .to_owned(),
                );
            }
            None => None,
        };
        let wheel = Self {
            hub,
            inner,
            outer,
            widths,
            angles,
            count,
            thickness,
            plate,
            shroud,
            splitters,
            hand: values.rotation.sign(),
        };
        wheel.check_room()?;
        Ok(wheel)
    }

    /// A blade leaves room to the next one everywhere.
    fn check_room(&self) -> Result<(), String> {
        const PLACES: u32 = 64;
        for i in 0..=PLACES {
            let r = self.inner + (self.outer - self.inner) * f64::from(i) / f64::from(PLACES);
            let more = match self.splitters {
                Some(from) if r >= from => 2.0,
                _ => 1.0,
            };
            let room = TAU * r / (more * f64::from(self.count)) * self.angle(r).sin();
            if room <= self.thickness {
                return Err(said(
                    "the wheel's blades run into each other: use fewer or thinner blades, or \
                     angles nearer to 90 degrees",
                    format!("{r} mm from the shaft they are {room} mm apart, middle to middle"),
                ));
            }
        }
        Ok(())
    }

    /// The front of the blades at the radius `r`.
    fn front(&self, r: f64) -> f64 {
        let part = (r - self.inner) / (self.outer - self.inner);
        self.plate + self.widths[0] + part * (self.widths[1] - self.widths[0])
    }

    /// The shroud's thickness along the shaft.
    fn shroud_height(&self) -> f64 {
        let slope = (self.widths[1] - self.widths[0]) / (self.outer - self.inner);
        self.shroud.unwrap_or(0.0) * slope.hypot(1.0)
    }

    /// The front of all that is outside the hub.
    fn top(&self) -> f64 {
        self.front(self.inner).max(self.front(self.outer)) + self.shroud_height()
    }

    /// The rotor's front end.
    pub(super) fn front_end(&self) -> f64 {
        self.top().max(self.hub.front())
    }

    /// The blade's angle to the circle at `r`.
    fn angle(&self, r: f64) -> f64 {
        let part = (r - self.inner) / (self.outer - self.inner);
        let least = 1f64.to_radians();
        (self.angles[0] + part * (self.angles[1] - self.angles[0])).clamp(least, PI - least)
    }

    /// How far the blade has turned about the shaft from the inlet to `r`.
    fn turned(&self, r: f64) -> f64 {
        let step = (r - self.inner) / f64::from(SUMMED);
        let slope = |i: u32| {
            let at = self.inner + step * f64::from(i);
            1.0 / (self.angle(at).tan() * at)
        };
        // By Simpson's rule.
        let sum: f64 = (0..=SUMMED)
            .map(|i| {
                let weight = match i {
                    0 | SUMMED => 1.0,
                    i if i % 2 == 1 => 4.0,
                    _ => 2.0,
                };
                weight * slope(i)
            })
            .sum();
        -self.hand * sum * step / 3.0
    }

    /// The point of the blade at `r` that is `off` its middle line, ahead of
    /// it the way the wheel turns.
    fn side(&self, r: f64, off: f64) -> [f64; 2] {
        let out = way(self.turned(r));
        let round = left(out).map(|x| self.hand * x);
        let (sin, cos) = self.angle(r).sin_cos();
        // The line runs out by sin β and back by cos β.
        let ahead = [0, 1].map(|k| cos * out[k] + sin * round[k]);
        along(along([0.0; 2], out, r), ahead, off)
    }

    /// The first blade's outline from `from` outward, longer than the blade
    /// at both ends.
    fn outline(&self, from: f64) -> Loop {
        let more = 0.6 * self.thickness + 0.005 * self.outer;
        let reach = [(from - more).max(0.5 * from), self.outer + more];
        let turn = (self.turned(reach[1]) - self.turned(reach[0])).abs();
        let spans = 6 + (turn / TURN).ceil() as u32;
        let half = 0.5 * self.thickness;
        let ahead = curve("ahead", |r| self.side(r, half), reach, spans);
        let behind = curve("behind", |r| self.side(r, -half), reach, spans);
        let mut outline = vec![behind];
        outline.push(line(
            "end",
            self.side(reach[1], -half),
            self.side(reach[1], half),
        ));
        outline.extend(reversed(vec![ahead]));
        outline.push(line(
            "start",
            self.side(reach[0], half),
            self.side(reach[0], -half),
        ));
        if self.hand > 0.0 {
            outline
        } else {
            reversed(outline)
        }
    }

    /// The first blade named `name`, from `from` to the wheel's outside and
    /// from inside the back plate to its front or into the shroud.
    fn blade<K: Kernel>(
        &self,
        maker: &Maker<'_, K>,
        name: &str,
        from: f64,
    ) -> Result<K::Shape, String> {
        const APART: &str = "the wheel's blades could not be cut to the wheel: change their angles";
        let into = 0.5 * self.shroud_height();
        let back = 0.5 * self.plate;
        let mut outline = self.outline(from);
        for (part, _) in &mut outline {
            *part = format!("{name}{part}");
        }
        let blank = maker.prism(
            vec![outline],
            0.0,
            [0.5 * back, self.top() + REACH],
            [&format!("{name}below"), &format!("{name}above")],
        )?;
        // At the wheel's rim and at its inlet the blade ends where the shroud
        // begins, and reaches into it only between them: on the shroud's own
        // cylinders it would cut the faces there into numbered pieces.
        let mut corners = vec![("back", [from, back]), ("outer", [self.outer, back])];
        if into > 0.0 {
            let slant = (2.0 * into).min(0.25 * (self.outer - from));
            let inside = |r: f64| [r, self.front(r) + into];
            corners.push(("front_outer", [self.outer, self.front(self.outer)]));
            corners.push(("front", inside(self.outer - slant)));
            if from <= self.inner {
                corners.push(("front_inner", inside(from + slant)));
                corners.push(("inner", [from, self.front(from)]));
            } else {
                corners.push(("inner", inside(from)));
            }
        } else {
            corners.push(("front", [self.outer, self.front(self.outer)]));
            corners.push(("inner", [from, self.front(from)]));
        }
        let corners: Vec<(String, [f64; 2])> = corners
            .into_iter()
            .map(|(part, at)| (format!("{name}{part}"), at))
            .collect();
        let corners: Vec<(&str, [f64; 2])> = corners
            .iter()
            .map(|(name, at)| (name.as_str(), *at))
            .collect();
        let room = maker.spun(
            polygon(&corners),
            // Half a turn from the blade's middle.
            PI + 0.5 * (self.turned(from) + self.turned(self.outer)),
        )?;
        let mut parts = maker.common(&blank, &room, APART)?;
        if parts.len() == 1 {
            Ok(parts.remove(0))
        } else {
            Err(APART.to_owned())
        }
    }

    /// The solid with its holes.
    pub(super) fn solid<K: Kernel>(
        &self,
        maker: &Maker<'_, K>,
        values: &FanDef<f64>,
    ) -> Result<K::Shape, String> {
        const NOT_ONE: &str = "the wheel's blades could not be joined with its plates: change their \
                               number, angles or thickness";
        const PARTS: [&str; 8] = [
            "ahead",
            "behind",
            "inner",
            "outer",
            "front",
            "front_outer",
            "front_inner",
            "back",
        ];
        // Between two blades.
        let seam = PI / f64::from(self.count);
        let (outer, plate) = (self.outer, self.plate);
        let radius = self.hub.radius;
        let mut base = vec![
            line("wheel_back", [0.0, 0.0], [outer, 0.0]),
            line("wheel_rim", [outer, 0.0], [outer, plate]),
            line("back_plate", [outer, plate], [radius, plate]),
        ];
        // The hub from the plate on.
        let mut hub = self.hub.outline();
        hub[0] = line("hub", [radius, plate], [radius, self.hub.span[1]]);
        base.extend(hub);
        base.push(line("", [0.0, self.hub.front()], [0.0, 0.0]));
        let base = maker.spun(base, seam)?;
        let mut blades = Vec::new();
        let turn = TAU / f64::from(self.count);
        let mut kinds = vec![("blade", self.inner, 0.0)];
        if let Some(from) = self.splitters {
            kinds.push(("splitter", from, 0.5 * turn));
        }
        for (kind, from, shift) in &kinds {
            let first = self.blade(maker, &format!("{kind}1_"), *from)?;
            for i in 0..self.count {
                let angle = shift + turn * f64::from(i);
                let number = i + 1;
                blades.push(if angle == 0.0 {
                    first.clone()
                } else {
                    maker.turned_copy(
                        &first,
                        angle,
                        [&format!("{kind}1_"), &format!("{kind}{number}_")],
                        &PARTS,
                    )?
                });
            }
        }
        let mut solid = maker.joined(base, &blades, NOT_ONE)?;
        if self.shroud.is_some() {
            let high = self.shroud_height();
            let [near, far] = [self.inner, outer].map(|r| self.front(r));
            let shroud = maker.spun(
                polygon(&[
                    ("shroud_inside", [self.inner, near]),
                    ("shroud_rim", [outer, far]),
                    ("shroud", [outer, far + high]),
                    ("shroud_inlet", [self.inner, near + high]),
                ]),
                seam,
            )?;
            solid = maker.joined(solid, &[shroud], NOT_ONE)?;
        }
        let sides = kinds.iter().flat_map(|(kind, ..)| {
            (1..=self.count)
                .flat_map(move |i| ["ahead", "behind"].map(|side| format!("{kind}{i}_{side}")))
        });
        maker.has(&solid, sides, NOT_ONE)?;
        self.hub.drilled(maker, values, solid)
    }
}

/// An ear's middle and the way it stands out.
struct Ear {
    at: [f64; 2],
    out: [f64; 2],
}

/// The spiral housing with its values checked.
pub(super) struct Scroll {
    /// Of the spiral at the tongue, inside, and how much it grows in a turn.
    start: f64,
    growth: f64,
    wall: f64,
    /// Inside along the shaft: the back's and the lid's.
    span: [f64; 2],
    /// Where the outlet ends along `u` and how high it is there.
    outlet: [f64; 2],
    /// `u` and `v` in the plane.
    blows: [f64; 2],
    up: [f64; 2],
    /// Where the outside of the outlet meets the spiral's.
    meets: f64,
    inlet: f64,
    ears: Option<[f64; 2]>,
}

impl Scroll {
    pub(super) fn new(
        values: &FanDef<f64>,
        given: &FanScroll<f64>,
        wheel: &Wheel,
    ) -> Result<Self, String> {
        let gap = above_zero(
            given.tongue_gap,
            "the gap between the wheel and the tongue must be greater than zero",
        )?;
        let wall = above_zero(given.wall, "the housing's wall must be greater than zero")?;
        let floor = above_zero(
            given.floor_gap,
            "the gap between the wheel and the back must be greater than zero",
        )?;
        let width = above_zero(
            given.outlet_width,
            "the outlet's width must be greater than zero",
        )?;
        let height = above_zero(
            given.outlet_height,
            "the outlet's height must be greater than zero",
        )?;
        let length = above_zero(
            given.outlet_length,
            "the outlet's length must be greater than zero",
        )?;
        let growth = above_zero(
            given.growth,
            "the spiral's growth must be greater than zero",
        )?;
        if growth <= wall {
            return Err(said(
                "the spiral closes on itself: it must grow by more than the wall's thickness in \
                 one turn",
                format!("it grows by {growth} mm, the wall is {wall} mm thick"),
            ));
        }
        let span = [-floor, width - floor];
        if wheel.top() >= span[1] {
            return Err(said(
                TOUCHES,
                format!(
                    "the wheel reaches {} mm to the front, the lid begins at {} mm",
                    wheel.top(),
                    span[1]
                ),
            ));
        }
        let inlet = 0.5
            * above_zero(
                given.inlet_diameter,
                "the housing's inlet diameter must be greater than zero",
            )?;
        if inlet >= wheel.outer {
            return Err(
                "the housing's inlet is larger than the wheel: use a smaller inlet".to_owned(),
            );
        }
        if wheel.hub.front() >= span[1] && wheel.hub.radius >= inlet {
            return Err(TOUCHES.to_owned());
        }
        if let Some(hole) = given.motor_hole_diameter {
            above_zero(
                hole,
                "the hole for the motor must be greater than zero: leave it out for none",
            )?;
            if given.both_inlets {
                return Err(
                    "a housing with an inlet in its back has no hole for the motor there: use one \
                     of the two"
                        .to_owned(),
                );
            }
            if 0.5 * hole >= wheel.outer {
                return Err("the hole for the motor is larger than the wheel".to_owned());
            }
        }
        let angle = given.outlet_angle.unwrap_or(0.0);
        if !angle.is_finite() {
            return Err("the outlet's direction must be a number".to_owned());
        }
        let blows = way(angle);
        let up = left(blows).map(|x| -values.rotation.sign() * x);
        let mut scroll = Self {
            start: wheel.outer + gap,
            growth,
            wall,
            span,
            outlet: [length, height],
            blows,
            up,
            meets: 0.0,
            inlet,
            ears: None,
        };
        // Where the spiral's outside has come down to the outlet's.
        let (mut low, mut high) = (0.0, 0.5 * PI);
        for _ in 0..60 {
            let middle = 0.5 * (low + high);
            if scroll.outside(middle)[1] > scroll.start {
                low = middle;
            } else {
                high = middle;
            }
        }
        scroll.meets = low;
        let least = scroll.outside(low)[0];
        if length <= least {
            return Err(said(
                "the outlet is too short: it must reach past the spiral's wall",
                format!("it must be longer than {least} mm"),
            ));
        }
        if let Some(ears) = &values.ears {
            let count = whole(ears.count, 1, 12, "the number of ears")?;
            let hole = above_zero(
                ears.hole_diameter,
                "the ears' holes must be greater than zero",
            )?;
            // Neighbors keep their holes apart.
            let each = (TAU - scroll.meets) / f64::from(count) * (scroll.start + wall);
            if each <= 2.0 * hole {
                return Err("the ears run into each other: use fewer or smaller holes".to_owned());
            }
            scroll.ears = Some([f64::from(count), hole]);
        }
        Ok(scroll)
    }

    /// The spiral's inside `turn` radians past the tongue, in `u` and `v`.
    fn inside(&self, turn: f64) -> [f64; 2] {
        let r = self.start + self.growth * turn / TAU;
        let (sin, cos) = turn.sin_cos();
        [r * sin, r * cos]
    }

    /// Straight out of the spiral at `turn`.
    fn normal(&self, turn: f64) -> [f64; 2] {
        let r = self.start + self.growth * turn / TAU;
        let slope = self.growth / TAU;
        let (sin, cos) = turn.sin_cos();
        // Square to the way it goes, (slope out, r round).
        let long = r.hypot(slope);
        [
            (r * sin - slope * cos) / long,
            (r * cos + slope * sin) / long,
        ]
    }

    fn outside(&self, turn: f64) -> [f64; 2] {
        along(self.inside(turn), self.normal(turn), self.wall)
    }

    /// A point of `u` and `v` in the plane.
    fn placed(&self, [u, v]: [f64; 2]) -> [f64; 2] {
        along(along([0.0; 2], self.blows, u), self.up, v)
    }

    /// A loop that follows the spiral outward, turned to run by the plane's
    /// angles: it does already where the wheel does.
    fn oriented(&self, outline: Loop) -> Loop {
        let turn = self.blows[0] * self.up[1] - self.blows[1] * self.up[0];
        if turn > 0.0 {
            reversed(outline)
        } else {
            outline
        }
    }

    /// The housing's outside, the lid's too.
    fn outer(&self, before: &str) -> Loop {
        let name = |part: &str| format!("{before}{part}");
        let [length, height] = self.outlet;
        let bottom = self.start + self.wall;
        let slope = (bottom + height - self.start - self.growth) / length;
        let end = |v: f64| self.placed([length, v]);
        let top = end(bottom + height + self.wall * slope.hypot(1.0));
        let from = self.placed(self.outside(self.meets));
        let to = self.placed(self.outside(TAU));
        let spans = 24;
        let spiral = curve(
            &name("outside"),
            |turn| self.placed(self.outside(turn)),
            [self.meets, TAU],
            spans,
        );
        self.oriented(vec![
            spiral,
            line(&name("outlet_top_outside"), to, top),
            line(&name("outlet_end"), top, end(self.start)),
            line(&name("outlet_bottom_outside"), end(self.start), from),
        ])
    }

    /// The air's room, open past the outlet's end.
    fn inner(&self) -> Loop {
        let [length, height] = self.outlet;
        let bottom = self.start + self.wall;
        let begin = self.start + self.growth;
        let slope = (bottom + height - begin) / length;
        let far = length + REACH;
        let point = |u: f64, v: f64| self.placed([u, v]);
        let top = point(far, begin + slope * far);
        let spiral = curve(
            "scroll",
            |turn| self.placed(self.inside(turn)),
            [0.0, TAU],
            24,
        );
        self.oriented(vec![
            spiral,
            line("outlet_top", point(0.0, begin), top),
            line("outlet_open", top, point(far, bottom)),
            line("outlet_bottom", point(far, bottom), point(0.0, bottom)),
            line("tongue", point(0.0, bottom), point(0.0, self.start)),
        ])
    }

    fn ear_places(&self) -> Vec<Ear> {
        let Some([count, hole]) = self.ears else {
            return Vec::new();
        };
        let each = (TAU - self.meets) / count;
        (0..count as u32)
            .map(|i| {
                let turn = self.meets + each * (f64::from(i) + 0.5);
                let out = self.normal(turn);
                let at = along(self.outside(turn), out, hole);
                Ear {
                    at: self.placed(at),
                    out: along(along([0.0; 2], self.blows, out[0]), self.up, out[1]),
                }
            })
            .collect()
    }

    /// `body` with the ears from `span`'s back to its front and their holes.
    fn with_ears<K: Kernel>(
        &self,
        maker: &Maker<'_, K>,
        body: K::Shape,
        span: [f64; 2],
        before: &str,
    ) -> Result<K::Shape, String> {
        const NOT_JOINED: &str = "the ears could not be joined with the housing: use fewer or \
                                  smaller ones";
        let Some([_, hole]) = self.ears else {
            return Ok(body);
        };
        let (mut body, mut holes) = (body, Vec::new());
        for (number, ear) in (1..).zip(self.ear_places()) {
            let name = |part: &str| format!("{before}ear{number}_{part}");
            // From halfway into the wall round the hole, which is half its
            // diameter off the wall.
            let base = along(ear.at, ear.out, -hole - 0.5 * self.wall);
            let side = left(ear.out);
            let round = ear.out[1].atan2(ear.out[0]);
            let corner = |p: [f64; 2], by: f64| along(p, side, by * hole);
            let outline = vec![
                line(&name("side1"), corner(base, -1.0), corner(ear.at, -1.0)),
                (
                    name("round"),
                    crate::profile::SegmentGeometry::Arc {
                        center: ear.at,
                        radius: hole,
                        start_angle: round - 0.5 * PI,
                        end_angle: round + 0.5 * PI,
                    },
                ),
                line(&name("side2"), corner(ear.at, 1.0), corner(base, 1.0)),
                line(&name("base"), corner(base, 1.0), corner(base, -1.0)),
            ];
            let solid = maker.prism(vec![outline], 0.0, span, [&name("back"), &name("front")])?;
            body = maker.joined(body, &[solid], NOT_JOINED)?;
            holes.push(maker.cylinder(
                ear.at,
                0.5 * hole,
                [span[0] - REACH, span[1] + REACH],
                0.0,
                [&name("hole_back"), &name("hole_front"), &name("hole")],
            )?);
        }
        maker.cut(body, &holes, NOT_JOINED)
    }

    /// The back with the spiral's wall.
    pub(super) fn solid<K: Kernel>(
        &self,
        maker: &Maker<'_, K>,
        given: &FanScroll<f64>,
    ) -> Result<K::Shape, String> {
        const APART: &str = "the spiral housing falls apart: use a thicker wall or a longer outlet";
        let [floor, top] = self.span;
        let back = floor - self.wall;
        let block = maker.prism(
            vec![self.outer("housing_")],
            0.0,
            [back, top],
            ["housing_back", "housing_front"],
        )?;
        let room = maker.prism(
            vec![self.inner()],
            0.0,
            [floor, top + REACH],
            ["housing_floor", "housing_open"],
        )?;
        let mut tools = vec![room];
        let hole = if given.both_inlets {
            Some(("inlet_back", self.inlet))
        } else {
            given
                .motor_hole_diameter
                .map(|diameter| ("motor_hole", 0.5 * diameter))
        };
        if let Some((name, radius)) = hole {
            tools.push(maker.cylinder(
                [0.0; 2],
                radius,
                [back - REACH, floor + 0.5 * (top - floor)],
                0.0,
                [&format!("{name}_back"), &format!("{name}_front"), name],
            )?);
        }
        let body = maker.cut(block, &tools, APART)?;
        self.with_ears(maker, body, [back, top], "")
    }

    /// The lid with the inlet.
    pub(super) fn lid<K: Kernel>(&self, maker: &Maker<'_, K>) -> Result<K::Shape, String> {
        let span = [self.span[1], self.span[1] + self.wall];
        let body = maker.prism(
            vec![self.outer("lid_")],
            0.0,
            span,
            ["lid_inside", "lid_outside"],
        )?;
        let body = maker.cut(
            body,
            &[maker.cylinder(
                [0.0; 2],
                self.inlet,
                [span[0] - REACH, span[1] + REACH],
                0.0,
                ["lid_inlet_back", "lid_inlet_front", "lid_inlet"],
            )?],
            "the inlet cuts the lid apart: use a smaller one",
        )?;
        self.with_ears(maker, body, span, "lid_")
    }

    /// Of the spiral at the tongue and after its turn, inside.
    pub(super) fn radii(&self) -> [f64; 2] {
        [self.start, self.start + self.growth]
    }

    /// Where the outlet ends and the way it blows, in the plane, with the
    /// middle of its height.
    pub(super) fn mouth(&self) -> ([f64; 2], [f64; 2]) {
        let [length, height] = self.outlet;
        (
            self.placed([length, self.start + self.wall + 0.5 * height]),
            self.blows,
        )
    }

    /// The middle of the housing's inside, along the shaft.
    pub(super) fn middle(&self) -> f64 {
        0.5 * (self.span[0] + self.span[1])
    }
}
