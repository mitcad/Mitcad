// SPDX-License-Identifier: MIT
//! The rotor of an axial or a ducted fan (mitcad#8138): the hub of every
//! kind of fan in numbers and as a solid, and the propeller's blades on it
//! with a ring round their tips. A blade under a ring ends halfway into it.

use std::f64::consts::{FRAC_PI_2, PI};

use super::definition::{FanHub, FanSide, NoseShape, ScrewCircle, ShaftBore};
use super::solids::{Loop, Maker, line, polygon};
use super::{FanDef, FanKind, above_zero, spacing, whole};
use crate::features::Operation;
use crate::features::propeller::blade::Blade;
use crate::features::propeller::bodies::{all_blades, blended, first_blade, holds_blades};
use crate::features::propeller::{BladeTip, Laid, PropellerDef, PropellerOutput};
use crate::kernel::Kernel;
use crate::notice::said;
use crate::profile::SegmentGeometry;
use crate::sketch::airfoil::AirfoilProfile;

/// How far a tool reaches past what it cuts, mm.
pub(super) const REACH: f64 = 1.0;

/// Places along a blade where it is measured.
const PLACES: u32 = 96;

const NO_PROFILE: &str = "a blade with an airfoil station needs a profile";

/// The room for a motor in the hub.
#[derive(Debug, Clone, Copy)]
struct Cup {
    radius: f64,
    /// The floor inside, along the shaft.
    floor: f64,
    open: FanSide,
}

/// A hub with its values checked.
#[derive(Debug, Clone, Copy)]
pub(super) struct Hub {
    pub(super) radius: f64,
    /// Its cylinder along the shaft, from the back.
    pub(super) span: [f64; 2],
    pub(super) nose: Option<(f64, NoseShape)>,
    cup: Option<Cup>,
}

impl Hub {
    /// The middle of its cylinder lies at 0, a blower's back.
    pub(super) fn new(values: &FanDef<f64>) -> Result<Self, String> {
        const DIAMETER: &str = "the hub's diameter must be greater than zero";
        const LENGTH: &str = "the hub's length must be greater than zero";
        let (radius, length) = match &values.hub {
            FanHub::Plain { diameter, length }
            | FanHub::Spinner {
                diameter, length, ..
            } => (
                0.5 * above_zero(*diameter, DIAMETER)?,
                above_zero(*length, LENGTH)?,
            ),
            FanHub::Cup {
                inner_diameter,
                depth,
                wall,
                ..
            } => {
                let wall = above_zero(*wall, "the motor cup's wall must be greater than zero")?;
                (
                    0.5 * above_zero(
                        *inner_diameter,
                        "the motor cup's inner diameter must be greater than zero",
                    )? + wall,
                    above_zero(*depth, "the motor cup's depth must be greater than zero")? + wall,
                )
            }
        };
        let back = if values.kind == FanKind::Blower {
            0.0
        } else {
            -0.5 * length
        };
        let span = [back, back + length];
        let nose = match &values.hub {
            FanHub::Spinner {
                nose_length, nose, ..
            } => Some((
                above_zero(
                    *nose_length,
                    "the spinner's length must be greater than zero",
                )?,
                *nose,
            )),
            _ => None,
        };
        let cup = match &values.hub {
            FanHub::Cup {
                inner_diameter,
                wall,
                open,
                ..
            } => Some(Cup {
                radius: 0.5 * inner_diameter,
                floor: match open {
                    FanSide::Front => span[0] + wall,
                    FanSide::Back => span[1] - wall,
                },
                open: *open,
            }),
            _ => None,
        };
        let hub = Self {
            radius,
            span,
            nose,
            cup,
        };
        hub.check_holes(values.bore.as_ref(), values.screws.as_ref())?;
        Ok(hub)
    }

    /// The front end, a spinner's tip included.
    pub(super) fn front(&self) -> f64 {
        self.span[1] + self.nose.map_or(0.0, |(length, _)| length)
    }

    /// How far out holes may reach.
    fn room(&self) -> f64 {
        self.cup.map_or(self.radius, |cup| cup.radius)
    }

    fn check_holes(
        &self,
        bore: Option<&ShaftBore<f64>>,
        screws: Option<&ScrewCircle<f64>>,
    ) -> Result<(), String> {
        let mut inside = 0.0;
        if let Some(bore) = bore {
            above_zero(
                bore.diameter,
                "the bore's diameter must be greater than zero",
            )?;
            inside = 0.5 * bore.diameter;
            if inside >= self.room() {
                return Err(
                    "the bore is too large for the hub: leave a wall between them".to_owned(),
                );
            }
            if let Some(across) = bore.across_flat
                && !(across > inside && across < bore.diameter)
            {
                return Err(
                    "a D-shaped shaft measures more than half its diameter and less than all of \
                     it across the flat"
                        .to_owned(),
                );
            }
        }
        if let Some(screws) = screws {
            let count = whole(screws.count, 1, 24, "the number of screw holes in the hub")?;
            let hole = 0.5
                * above_zero(
                    screws.diameter,
                    "the screw holes' diameter must be greater than zero",
                )?;
            let circle = 0.5 * screws.circle_diameter;
            if !(circle - hole > inside && circle + hole < self.room()) {
                return Err(
                    "the screw holes must lie in the hub, between its bore and its outside: \
                     change their circle or their diameter"
                        .to_owned(),
                );
            }
            if count > 1 && circle * (PI / f64::from(count)).sin() <= hole {
                return Err(
                    "the hub's screw holes run into each other: use fewer or smaller holes or a \
                     larger circle"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }

    /// Its outline from its round side's back end to the shaft, a spinner
    /// with it.
    pub(super) fn outline(&self) -> Loop {
        let (r, [back, front]) = (self.radius, self.span);
        let mut outline = vec![line("hub", [r, back], [r, front])];
        let Some((length, shape)) = self.nose else {
            outline.push(line("hub_front", [r, front], [0.0, front]));
            return outline;
        };
        let end = front + length;
        outline.push(match shape {
            NoseShape::Conical => line("spinner", [r, front], [0.0, end]),
            NoseShape::Parabolic => (
                "spinner".to_owned(),
                SegmentGeometry::BSpline {
                    degree: 2,
                    poles: vec![[r, front], [0.5 * r, end], [0.0, end]],
                    weights: Vec::new(),
                    knots: vec![0.0, 1.0],
                    multiplicities: vec![3, 3],
                    periodic: false,
                },
            ),
            NoseShape::Elliptical => ("spinner".to_owned(), quarter([0.0, front], r, length)),
        });
        outline
    }

    /// The hub without its holes, a cylinder whose seam is at `seam`, or
    /// with its spinner one solid of revolution.
    fn solid<K: Kernel>(&self, maker: &Maker<'_, K>, seam: f64) -> Result<K::Shape, String> {
        if self.nose.is_none() {
            return maker.cylinder(
                [0.0; 2],
                self.radius,
                self.span,
                seam,
                ["hub_back", "hub_front", "hub"],
            );
        }
        let back = self.span[0];
        let mut outline = vec![line("hub_back", [0.0, back], [self.radius, back])];
        outline.extend(self.outline());
        outline.push(line("", [0.0, self.front()], [0.0, back]));
        maker.spun(outline, seam)
    }

    /// `solid` with the motor's cup, the shaft's bore and the screw holes,
    /// all of them through what is there.
    pub(super) fn drilled<K: Kernel>(
        &self,
        maker: &Maker<'_, K>,
        values: &FanDef<f64>,
        solid: K::Shape,
    ) -> Result<K::Shape, String> {
        const APART: &str = "the hub's holes cut the rotor apart: use smaller ones or a larger hub";
        let through = [self.span[0] - REACH, self.front() + REACH];
        let mut tools = Vec::new();
        if let Some(cup) = &self.cup {
            let (reach, names) = match cup.open {
                FanSide::Front => (
                    [cup.floor, through[1]],
                    ["cup_floor", "cup_open", "cup_inside"],
                ),
                FanSide::Back => (
                    [through[0], cup.floor],
                    ["cup_open", "cup_floor", "cup_inside"],
                ),
            };
            tools.push(maker.cylinder([0.0; 2], cup.radius, reach, 0.0, names)?);
        }
        if let Some(bore) = &values.bore {
            tools.push(maker.shaft_hole(bore.diameter, bore.across_flat, through)?);
        }
        if let Some(screws) = &values.screws {
            tools.extend(maker.holes(
                "screw_hole",
                screws.count.round() as u32,
                [screws.circle_diameter, screws.diameter],
                0.0,
                through,
            )?);
        }
        maker.cut(solid, &tools, APART)
    }
}

/// The quarter of an ellipse from the side of its half axis `across` to the
/// end of its half axis `along`, both from `center`.
fn quarter(center: [f64; 2], across: f64, along: f64) -> SegmentGeometry {
    if (across - along).abs() < 1e-9 * across {
        SegmentGeometry::Arc {
            center,
            radius: across,
            start_angle: 0.0,
            end_angle: FRAC_PI_2,
        }
    } else if across > along {
        SegmentGeometry::EllipseArc {
            center,
            major_radius: across,
            minor_radius: along,
            rotation: 0.0,
            start_angle: 0.0,
            end_angle: FRAC_PI_2,
        }
    } else {
        SegmentGeometry::EllipseArc {
            center,
            major_radius: along,
            minor_radius: across,
            rotation: FRAC_PI_2,
            start_angle: 1.5 * PI,
            end_angle: 2.0 * PI,
        }
    }
}

/// The blades as a propeller's, on the hub of the fan.
pub(super) fn blades(values: &FanDef<f64>, hub: &Hub) -> Result<PropellerDef<f64>, String> {
    let airfoil = |s: &super::BladeStation<f64>| {
        matches!(
            s.section,
            super::BladeSection::Airfoil { profile: None, .. }
        )
    };
    let profile = match &values.profile {
        Some(profile) => profile.clone(),
        None if values.stations.iter().any(airfoil) => return Err(NO_PROFILE.to_owned()),
        // Read by no station.
        None => Box::new(AirfoilProfile::from_designation("0012")?),
    };
    let outer = 0.5 * values.diameter;
    let inside = values
        .ring
        .as_ref()
        .map_or(0.0, |ring| 0.5 * ring.thickness);
    let mut stations = values.stations.clone();
    if values.ring.is_some() {
        // Shares of the rotor's radius, not of the blades'; the last station
        // no farther than they reach.
        for station in &mut stations {
            if let Some(ratio) = station.radius_ratio.take() {
                station.radius = Some(ratio * outer);
            }
        }
        if let Some(radius) = stations.last_mut().and_then(|s| s.radius.as_mut())
            && *radius <= outer
        {
            *radius = radius.min(outer - inside);
        }
    }
    Ok(PropellerDef {
        plane: None,
        center: Default::default(),
        start_angle: None,
        rotation: values.rotation,
        used_as: Default::default(),
        diameter: values.diameter - 2.0 * inside,
        count: values.count,
        hub_diameter: 2.0 * hub.radius,
        hub_length: hub.span[1] - hub.span[0],
        bore_diameter: None,
        profile,
        stations,
        pitch: values.pitch,
        twist_axis_ratio: values.twist_axis_ratio,
        trailing_edge: values.trailing_edge.clone(),
        tip: if values.ring.is_some() {
            BladeTip::Cylindrical
        } else {
            values.tip.clone()
        },
        least_thickness: values.least_thickness,
        transition: None,
        blend_radius: values.blend_radius,
        output: PropellerOutput::Joined,
        operation: Operation::NewBody,
        participants: Vec::new(),
        at: None,
        links: Default::default(),
    })
}

/// What `blade` covers along the shaft between the shares `from` and `to` of
/// its way from the hub to its end, from the middle of its hub.
pub(super) fn covers(blade: &Blade, [from, to]: [f64; 2]) -> [f64; 2] {
    let way = blade.end() - blade.hub_radius;
    (0..=PLACES)
        .map(|i| from + (to - from) * f64::from(i) / f64::from(PLACES))
        .flat_map(|share| blade.round_at(blade.hub_radius + share * way))
        .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], p| {
            [low.min(p[2]), high.max(p[2])]
        })
}

/// A rotor of blades with everything about it checked that needs no kernel.
pub(super) struct Rotor {
    pub(super) hub: Hub,
    pub(super) laid: Laid,
    /// The blades alone, and their tips, along the shaft.
    pub(super) blades: [f64; 2],
    pub(super) tips: [f64; 2],
    /// Where the ring lies along the shaft.
    ring: Option<[f64; 2]>,
}

impl Rotor {
    pub(super) fn new(values: &FanDef<f64>) -> Result<Self, String> {
        let hub = Hub::new(values)?;
        above_zero(
            values.diameter,
            "the rotor's diameter must be greater than zero",
        )?;
        let inner = match &values.ring {
            Some(ring) => {
                above_zero(ring.width, "the tip ring's width must be greater than zero")?;
                0.5 * values.diameter
                    - above_zero(
                        ring.thickness,
                        "the tip ring's thickness must be greater than zero",
                    )?
            }
            None => 0.5 * values.diameter,
        };
        if hub.radius >= inner {
            return Err(
                "the hub leaves no room for the blades: use a smaller hub or a larger diameter"
                    .to_owned(),
            );
        }
        let blade = Blade::new(&blades(values, &hub)?)?;
        let angles = spacing::angles(blade.count, values.spacing_angle)?;
        let laid = Laid::at(blade, angles)?;
        let blades = covers(&laid.blade, [0.0, 1.0]);
        // From the ring's inside on.
        let share =
            |radius: f64| ((radius - hub.radius) / (laid.blade.end() - hub.radius)).clamp(0.0, 1.0);
        let tips = covers(
            &laid.blade,
            [share(inner.min(0.98 * laid.blade.radius)), 1.0],
        );
        let ring = match &values.ring {
            Some(ring) => {
                let middle = 0.5 * (tips[0] + tips[1]);
                if ring.width <= tips[1] - tips[0] {
                    return Err(said(
                        "the tip ring is too narrow for the blades: make it wider, or the blades \
                         flatter or narrower at the tip",
                        format!(
                            "the blades are {} mm wide along the shaft at the ring",
                            tips[1] - tips[0]
                        ),
                    ));
                }
                Some([middle - 0.5 * ring.width, middle + 0.5 * ring.width])
            }
            None => None,
        };
        Ok(Self {
            hub,
            laid,
            blades,
            tips,
            ring,
        })
    }

    /// Everything of it along the shaft, from the back to the front.
    pub(super) fn reach(&self) -> [f64; 2] {
        let ring = self.ring.unwrap_or(self.blades);
        [
            self.hub.span[0].min(self.blades[0]).min(ring[0]),
            self.hub.front().max(self.blades[1]).max(ring[1]),
        ]
    }

    /// What lies next to the duct, along the shaft.
    pub(super) fn rim(&self) -> [f64; 2] {
        self.ring.unwrap_or(self.tips)
    }

    /// The solid: the hub with its blades, their ring, and the holes last.
    pub(super) fn solid<K: Kernel>(
        &self,
        maker: &Maker<'_, K>,
        values: &FanDef<f64>,
    ) -> Result<K::Shape, String> {
        const NOT_ONE: &str = "the blades and the hub do not make one solid: use a larger hub or a \
                               smaller root";
        let (kernel, feature, laid) = (maker.kernel, maker.feature, &self.laid);
        let seam = 0.5 * laid.angles.get(1).copied().unwrap_or(2.0 * PI);
        let hub = self.hub.solid(maker, seam)?;
        let first = first_blade(kernel, feature, &maker.frame, laid)?;
        let blades = all_blades(kernel, feature, &maker.frame, laid, first)?;
        let mut solid = maker.joined(hub, &blades, NOT_ONE)?;
        holds_blades(kernel, feature, &solid, laid, true)?;
        if let Some(radius) = values.blend_radius {
            solid = blended(kernel, feature, &solid, laid, radius)?;
        }
        if let (Some(ring), Some([back, front])) = (&values.ring, self.ring) {
            let (outer, inner) = (
                0.5 * values.diameter,
                0.5 * values.diameter - ring.thickness,
            );
            let outline = polygon(&[
                ("ring_back", [inner, back]),
                ("ring_outside", [outer, back]),
                ("ring_front", [outer, front]),
                ("ring_inside", [inner, front]),
            ]);
            let ring = maker.spun(outline, seam)?;
            solid = maker.joined(
                solid,
                &[ring],
                "the tip ring could not be joined with the blades: change its width or thickness",
            )?;
        }
        holds_blades(kernel, feature, &solid, laid, values.ring.is_none())?;
        self.hub.drilled(maker, values, solid)
    }
}
