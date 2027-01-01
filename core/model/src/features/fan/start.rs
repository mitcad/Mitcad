// SPDX-License-Identifier: MIT
//! The values a fan begins with (mitcad#8138): a kind and a size give a
//! definition that makes a fan, and what the user has given of it stays,
//! unless no fan of that size has it.
//!
//! An axial fan's size is its frame's side, without a frame its rotor's
//! diameter, a ducted fan's the rotor's diameter and a blower's the wheel's. The standard frames' hole spacings
//! are those of several makers' data sheets, checked for each size.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{
    BladeSection, BladeStation, BladeTip, FanDef, FanDuct, FanFrame, FanHub, FanKind, FanNozzle,
    FanScroll, FanSide, FanStator, FanWheel, MotorMount, MountEars, NoseShape, Plan, Rotation,
    ScrewCircle, ShaftBore, TipRing, WireGap,
};
use crate::features::Operation;
use crate::sketch::airfoil::{AirfoilProfile, TrailingEdge};

/// The standard square frames: the side and the hole spacing, mm.
pub const FRAMES: [[f64; 2]; 6] = [
    [40.0, 32.0],
    [60.0, 50.0],
    [80.0, 71.5],
    [92.0, 82.5],
    [120.0, 105.0],
    [140.0, 124.5],
];

/// The sizes a fan of any kind may begin with, mm.
const SIZES: [f64; 2] = [25.0, 2000.0];

/// How a wheel's blades lean where they leave it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WheelBlades {
    #[default]
    Backward,
    Straight,
    Forward,
}

/// The hub's kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubKind {
    Plain,
    Cup,
    Spinner,
}

/// The parts a fan may have or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FanOption {
    Bore,
    /// The flat of a D-shaped shaft.
    Flat,
    Screws,
    UnevenSpacing,
    LeastThickness,
    Blend,
    Ring,
    /// The frame, the duct or the spiral with everything that hangs on it.
    Housing,
    Holes,
    Corners,
    Inlet,
    Mount,
    MountBore,
    Lip,
    Nozzle,
    Stator,
    Tail,
    Motor,
    Wires,
    Shroud,
    Splitters,
    MotorHole,
    Ears,
}

/// What a fan is asked for by.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    pub kind: FanKind,
    /// Left out: 120 mm, 70 mm and 80 mm by the kind.
    #[serde(default)]
    pub size: Option<f64>,
    /// Left out: a motor cup, a spinner and a plain hub by the kind.
    #[serde(default)]
    pub hub: Option<HubKind>,
    /// A blower's.
    #[serde(default)]
    pub blades: WheelBlades,
    #[serde(default)]
    pub with: BTreeSet<FanOption>,
    #[serde(default)]
    pub without: BTreeSet<FanOption>,
    /// Values that stay as they are, by the slots of their parameters, mm,
    /// radians and fractions.
    #[serde(default)]
    pub keep: BTreeMap<String, f64>,
}

/// What it begins with.
#[derive(Debug, Clone)]
pub struct Started {
    pub definition: FanDef<f64>,
    /// The same with every part it may have.
    pub full: FanDef<f64>,
    pub size: f64,
    pub hub: HubKind,
    pub options: BTreeSet<FanOption>,
    /// The slots of the kept values that no fan of this size has, which now
    /// have the values of the size, and what was wrong with them.
    pub dropped: BTreeMap<String, String>,
}

/// A length one would write down: to a tenth of a millimeter, from 20 mm on
/// to a half.
fn neat(value: f64) -> f64 {
    if value >= 20.0 {
        (2.0 * value).round() / 2.0
    } else {
        ((10.0 * value).round() / 10.0).max(0.1)
    }
}

/// Between the hole spacings of the standard frames, beyond them in their
/// proportion.
fn hole_spacing(size: f64) -> f64 {
    let [first, .., last] = FRAMES;
    if size <= first[0] {
        return size * first[1] / first[0];
    }
    if size >= last[0] {
        return size * last[1] / last[0];
    }
    let i = FRAMES.partition_point(|frame| frame[0] < size).max(1);
    let ([a, from], [b, to]) = (FRAMES[i - 1], FRAMES[i]);
    from + (to - from) * (size - a) / (b - a)
}

fn station(id: &str, ratio: f64, angle: f64, section: BladeSection<f64>) -> BladeStation<f64> {
    BladeStation {
        id: id.to_owned(),
        name: None,
        radius: None,
        radius_ratio: Some(ratio),
        section,
        blade_angle: Some(angle.to_radians()),
        sweep: None,
        lean: None,
    }
}

/// The hub of its kind round a motor of this size.
fn hub(kind: HubKind, diameter: f64, length: f64) -> FanHub<f64> {
    let wall = neat((0.04 * diameter).max(1.2));
    match kind {
        HubKind::Plain => FanHub::Plain { diameter, length },
        HubKind::Cup => FanHub::Cup {
            inner_diameter: diameter - 2.0 * wall,
            depth: length - wall,
            wall,
            open: FanSide::Back,
        },
        HubKind::Spinner => FanHub::Spinner {
            diameter,
            length,
            nose_length: neat(0.75 * diameter),
            nose: NoseShape::Elliptical,
        },
    }
}

/// A fan of nothing but a hub.
fn bare(kind: FanKind, diameter: f64, count: f64, hub: FanHub<f64>, wide: f64) -> FanDef<f64> {
    FanDef {
        kind,
        plane: None,
        center: Default::default(),
        start_angle: None,
        rotation: Rotation::Clockwise,
        diameter,
        count,
        hub,
        bore: Some(ShaftBore {
            diameter: neat(0.1 * wide),
            across_flat: Some(neat(0.1 * wide) * 0.8),
        }),
        screws: Some(ScrewCircle {
            count: 4.0,
            circle_diameter: neat(0.5 * wide),
            diameter: neat(0.08 * wide),
        }),
        spacing_angle: None,
        profile: None,
        stations: Vec::new(),
        pitch: None,
        twist_axis_ratio: None,
        trailing_edge: TrailingEdge::Standard,
        tip: BladeTip::Cylindrical,
        least_thickness: None,
        blend_radius: None,
        ring: None,
        tip_gap: None,
        frame: None,
        mount: None,
        duct: None,
        nozzle: None,
        stator: None,
        wires: None,
        wheel: None,
        scroll: None,
        ears: None,
        leave_out: Vec::new(),
        operation: Operation::NewBody,
        at: None,
        links: Default::default(),
    }
}

/// A ring wide enough for a blade of this chord and angle at its tip.
fn ring(chord: f64, angle: f64, thickness: f64) -> TipRing<f64> {
    TipRing {
        width: neat(1.05 * chord * angle.to_radians().sin() + 4.0 * thickness),
        thickness: neat(1.2 * thickness),
    }
}

/// What an axial fan's opening leaves of its frame at the narrowest, and the
/// gap in it.
fn round_the_rotor(size: f64) -> [f64; 2] {
    [neat((0.02 * size).max(1.0)), neat((0.008 * size).max(0.4))]
}

/// An axial fan that has no frame: the one whose frame would be as large as
/// its rotor needs.
fn frameless(diameter: f64, kind: HubKind) -> FanDef<f64> {
    let mut size = diameter;
    for _ in 0..8 {
        let [wall, gap] = round_the_rotor(size);
        size = diameter + 2.0 * (wall + gap);
    }
    FanDef {
        diameter,
        ..axial(size, kind)
    }
}

fn axial(size: f64, kind: HubKind) -> FanDef<f64> {
    let [wall, gap] = round_the_rotor(size);
    let diameter = size - 2.0 * (wall + gap);
    let depth = if size <= FRAMES[5][0] {
        neat((0.5 * size).min(25.0))
    } else {
        neat(0.18 * size)
    };
    let (inset, thick) = (neat(0.04 * depth), neat((0.1 * depth).max(1.5)));
    let wide = neat(0.38 * size);
    let length = depth - inset - thick - neat(0.06 * depth);
    let plate = neat((0.0125 * size).max(0.8));
    let blade = |id: &str, ratio: f64, chord: f64, angle: f64| {
        let section = BladeSection::Plate {
            chord: neat(chord * size),
            thickness: plate,
            camber_ratio: Some(0.07),
            camber_position_ratio: None,
        };
        station(id, ratio, angle, section)
    };
    let hole = neat((0.1 * size).min(4.3));
    FanDef {
        spacing_angle: Some(5f64.to_radians()),
        stations: vec![
            blade("s1", 0.42, 0.16, 42.0),
            blade("s2", 0.7, 0.2, 30.0),
            blade("s3", 1.0, 0.24, 22.0),
        ],
        twist_axis_ratio: Some(0.5),
        least_thickness: Some(plate),
        blend_radius: Some(neat(0.5 * plate)),
        ring: Some(ring(0.24 * size, 22.0, plate)),
        tip_gap: Some(gap),
        frame: Some(FanFrame {
            size,
            depth,
            inset,
            hole_spacing: Some(neat(hole_spacing(size))),
            hole_diameter: Some(hole),
            corner_radius: Some(neat(0.04 * size)),
            inlet_radius: Some(0.6 * wall),
        }),
        mount: Some(MotorMount {
            diameter: wide,
            thickness: thick,
            struts: 4.0,
            strut_width: neat((0.03 * size).max(1.5)),
            strut_angle: Some(15f64.to_radians()),
            side: FanSide::Back,
            bore_diameter: Some(neat(0.25 * wide)),
        }),
        ..bare(FanKind::Axial, diameter, 7.0, hub(kind, wide, length), wide)
    }
}

fn ducted(size: f64, kind: HubKind) -> Result<FanDef<f64>, String> {
    let wide = neat(0.46 * size);
    let length = neat(0.3 * size);
    let gap = neat((0.005 * size).max(0.3));
    let wall = neat((0.02 * size).max(1.0));
    let least = neat((0.01 * size).max(0.6));
    let front = 0.5 * length + neat(0.1 * size);
    let behind = neat(0.06 * size);
    let housing = neat(0.5 * size);
    let blade = |id: &str, ratio: f64, chord: f64, angle: f64| {
        let section = BladeSection::Airfoil {
            chord: neat(chord * size),
            profile: None,
        };
        station(id, ratio, angle, section)
    };
    let profile = AirfoilProfile::from_designation("4409")?;
    // The outlet a little behind the motor housing, round its tail.
    let back = 0.5 * length + behind + housing + neat(0.2 * size);
    Ok(FanDef {
        spacing_angle: Some(5f64.to_radians()),
        profile: Some(Box::new(profile)),
        stations: vec![
            blade("s1", 0.5, 0.24, 50.0),
            blade("s2", 0.75, 0.24, 37.0),
            blade("s3", 1.0, 0.22, 29.0),
        ],
        twist_axis_ratio: Some(0.4),
        least_thickness: Some(least),
        blend_radius: Some(neat(0.01 * size)),
        ring: Some(ring(0.22 * size, 29.0, wall)),
        tip_gap: Some(gap),
        duct: Some(FanDuct {
            wall,
            front,
            length: front + back,
            lip_radius: Some(neat(0.07 * size)),
        }),
        nozzle: Some(FanNozzle {
            length: neat(0.25 * size),
            area_ratio: 0.9,
        }),
        stator: Some(FanStator {
            count: 5.0,
            chord: neat(0.3 * size),
            thickness: neat((0.02 * size).max(0.8)),
            camber_ratio: Some(0.08),
            hub_angle: 22f64.to_radians(),
            tip_angle: 14f64.to_radians(),
            gap: behind,
            housing_diameter: wide,
            housing_length: housing,
            tail_length: Some(neat(0.4 * size)),
            motor_diameter: Some(neat(wide - 2.0 * (0.03 * size).max(1.0))),
            motor_length: Some(neat(0.42 * size)),
        }),
        wires: Some(WireGap {
            width: neat(0.07 * size),
            length: neat(0.12 * size),
        }),
        ..bare(FanKind::Ducted, size, 6.0, hub(kind, wide, length), wide)
    })
}

fn blower(size: f64, kind: HubKind, blades: WheelBlades) -> FanDef<f64> {
    // The count, the angles, and the inlet and the widths by the size.
    let (count, [first, last], [eye, near, far]) = match blades {
        WheelBlades::Backward => (9.0, [30.0, 45.0], [0.5, 0.25, 0.18]),
        WheelBlades::Straight => (8.0, [90.0, 90.0], [0.5, 0.25, 0.18]),
        WheelBlades::Forward => (24.0, [60.0, 140.0], [0.76, 0.3, 0.3]),
    };
    let wide = neat(0.28 * size);
    let plate = neat((0.02 * size).max(1.0));
    let thickness = neat((0.015 * size).max(0.8));
    let shroud = neat((0.015 * size).max(0.8));
    let wall = neat((0.025 * size).max(1.2));
    let floor = neat((0.02 * size).max(0.8));
    let widths = [neat(near * size), neat(far * size)];
    let eye = neat(eye * size);
    // Room for the wheel with a shroud, whose slope makes it a little
    // higher.
    let inside = 2.0 * floor + plate + widths[0].max(widths[1]) + 1.2 * shroud;
    let height = neat(0.4 * size);
    FanDef {
        wheel: Some(FanWheel {
            inlet_diameter: eye,
            inlet_width: widths[0],
            outlet_width: widths[1],
            inlet_angle: f64::to_radians(first),
            outlet_angle: f64::to_radians(last),
            blade_thickness: thickness,
            back_plate: plate,
            shroud: Some(shroud),
            splitter_ratio: Some(0.5),
        }),
        scroll: Some(FanScroll {
            tongue_gap: neat(0.06 * size),
            growth: neat(0.42 * size),
            outlet_width: neat(inside + 0.1),
            outlet_height: height,
            outlet_length: neat(0.6 * size),
            outlet_angle: Some(0.0),
            wall,
            floor_gap: floor,
            inlet_diameter: eye,
            both_inlets: false,
            motor_hole_diameter: Some(neat(0.15 * size)),
        }),
        ears: Some(MountEars {
            count: 4.0,
            hole_diameter: neat((0.05 * size).min(4.3)),
        }),
        ..bare(
            FanKind::Blower,
            size,
            count,
            hub(kind, wide, neat(0.24 * size)),
            wide,
        )
    }
}

impl FanKind {
    fn size(self) -> f64 {
        match self {
            Self::Axial => 120.0,
            Self::Ducted => 70.0,
            Self::Blower => 80.0,
        }
    }

    fn hub(self) -> HubKind {
        match self {
            Self::Axial => HubKind::Cup,
            Self::Ducted => HubKind::Spinner,
            Self::Blower => HubKind::Plain,
        }
    }

    /// The parts a fan of the kind may have, each with whether it begins
    /// with it.
    fn options(self) -> Vec<(FanOption, bool)> {
        use FanOption::*;
        let hub = [(Bore, true), (Flat, false), (Screws, false)];
        let blades = [
            (UnevenSpacing, false),
            (LeastThickness, true),
            (Blend, false),
            (Ring, false),
            (Housing, true),
        ];
        let own: &[(FanOption, bool)] = match self {
            Self::Axial => &[
                (Holes, true),
                (Corners, true),
                (Inlet, true),
                (Mount, true),
                (MountBore, false),
            ],
            Self::Ducted => &[
                (Lip, true),
                (Nozzle, true),
                (Stator, true),
                (Tail, true),
                (Motor, true),
                (Wires, false),
            ],
            Self::Blower => &[
                (Housing, true),
                (Shroud, false),
                (Splitters, false),
                (MotorHole, true),
                (Ears, true),
            ],
        };
        let blades = if self == Self::Blower {
            &[][..]
        } else {
            &blades[..]
        };
        hub.iter().chain(blades).chain(own).copied().collect()
    }
}

/// Takes a part out of the definition with everything that hangs on it.
fn leave(def: &mut FanDef<f64>, option: FanOption) {
    match option {
        FanOption::Bore => def.bore = None,
        FanOption::Flat => {
            if let Some(bore) = &mut def.bore {
                bore.across_flat = None;
            }
        }
        FanOption::Screws => def.screws = None,
        FanOption::UnevenSpacing => def.spacing_angle = None,
        FanOption::LeastThickness => def.least_thickness = None,
        FanOption::Blend => def.blend_radius = None,
        FanOption::Ring => def.ring = None,
        FanOption::Housing => {
            def.tip_gap = None;
            def.frame = None;
            def.mount = None;
            def.duct = None;
            def.nozzle = None;
            def.stator = None;
            def.wires = None;
            def.scroll = None;
            def.ears = None;
        }
        FanOption::Holes => {
            if let Some(frame) = &mut def.frame {
                frame.hole_spacing = None;
                frame.hole_diameter = None;
            }
        }
        FanOption::Corners => {
            if let Some(frame) = &mut def.frame {
                frame.corner_radius = None;
            }
        }
        FanOption::Inlet => {
            if let Some(frame) = &mut def.frame {
                frame.inlet_radius = None;
            }
        }
        FanOption::Mount => def.mount = None,
        FanOption::MountBore => {
            if let Some(mount) = &mut def.mount {
                mount.bore_diameter = None;
            }
        }
        FanOption::Lip => {
            if let Some(duct) = &mut def.duct {
                duct.lip_radius = None;
            }
        }
        FanOption::Nozzle => def.nozzle = None,
        FanOption::Stator => {
            def.stator = None;
            def.wires = None;
        }
        FanOption::Tail => {
            if let Some(stator) = &mut def.stator {
                stator.tail_length = None;
            }
        }
        FanOption::Motor => {
            if let Some(stator) = &mut def.stator {
                stator.motor_diameter = None;
                stator.motor_length = None;
            }
        }
        FanOption::Wires => def.wires = None,
        FanOption::Shroud => {
            if let Some(wheel) = &mut def.wheel {
                wheel.shroud = None;
            }
        }
        FanOption::Splitters => {
            if let Some(wheel) = &mut def.wheel {
                wheel.splitter_ratio = None;
            }
        }
        FanOption::MotorHole => {
            if let Some(scroll) = &mut def.scroll {
                scroll.motor_hole_diameter = None;
            }
        }
        FanOption::Ears => def.ears = None,
    }
}

/// The definition with the values of `kept` at their slots.
fn with_values(def: &FanDef<f64>, kept: &BTreeMap<&str, f64>) -> FanDef<f64> {
    let mapped = def.map_params(&mut |slot, value| {
        Ok::<f64, std::convert::Infallible>(kept.get(slot).copied().unwrap_or(*value))
    });
    match mapped {
        Ok(def) => def,
        Err(never) => match never {},
    }
}

/// See the module.
pub fn start(asked: &Asked) -> Result<Started, String> {
    let size = asked.size.unwrap_or_else(|| asked.kind.size());
    if !(SIZES[0]..=SIZES[1]).contains(&size) {
        return Err(format!(
            "a fan begins with a size from {} to {} mm",
            SIZES[0], SIZES[1]
        ));
    }
    let kind = asked.hub.unwrap_or_else(|| asked.kind.hub());
    let full = match asked.kind {
        FanKind::Axial if asked.without.contains(&FanOption::Housing) => frameless(size, kind),
        FanKind::Axial => axial(size, kind),
        FanKind::Ducted => ducted(size, kind)?,
        FanKind::Blower => blower(size, kind, asked.blades),
    };
    let offered = asked.kind.options();
    if let Some(option) = asked
        .with
        .iter()
        .chain(&asked.without)
        .find(|option| !offered.iter().any(|(own, _)| own == *option))
    {
        return Err(format!("this kind of fan has no option {option:?}"));
    }
    let mut definition = full.clone();
    let mut options = BTreeSet::new();
    for (option, own) in offered {
        if (own || asked.with.contains(&option)) && !asked.without.contains(&option) {
            options.insert(option);
        } else {
            leave(&mut definition, option);
        }
    }
    // As many of the kept values as make a fan together: all of them, or
    // each one the others leave possible.
    let mut kept: BTreeMap<&str, f64> = BTreeMap::new();
    let mut dropped: BTreeMap<String, String> = BTreeMap::new();
    let whole: BTreeMap<&str, f64> = asked.keep.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let all = with_values(&definition, &whole);
    // Planned once: a start takes as long as its plans.
    let definition = if Plan::new(&all).is_ok() {
        kept = whole;
        all
    } else {
        // Twice: one may be possible only with another behind it.
        for _ in 0..2 {
            for (slot, value) in &whole {
                if kept.contains_key(slot) {
                    continue;
                }
                kept.insert(slot, *value);
                match Plan::new(&with_values(&definition, &kept)) {
                    Ok(_) => {
                        dropped.remove(*slot);
                    }
                    Err(wrong) => {
                        kept.remove(slot);
                        dropped.insert((*slot).to_owned(), wrong);
                    }
                }
            }
        }
        let left = with_values(&definition, &kept);
        Plan::new(&left)?;
        left
    };
    Ok(Started {
        full: with_values(&full, &kept),
        definition,
        size,
        hub: kind,
        options,
        dropped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(kind: FanKind, size: Option<f64>) -> Asked {
        Asked {
            kind,
            size,
            hub: None,
            blades: WheelBlades::Backward,
            with: BTreeSet::new(),
            without: BTreeSet::new(),
            keep: BTreeMap::new(),
        }
    }

    /// What does not begin at `size`: every kind with every hub, a blower with
    /// every form of blades, each as it comes and with one part changed.
    fn wrong_at(size: f64) -> Vec<String> {
        let mut wrong = Vec::new();
        for kind in [FanKind::Axial, FanKind::Ducted, FanKind::Blower] {
            for hub in [HubKind::Plain, HubKind::Cup, HubKind::Spinner] {
                for blades in [
                    WheelBlades::Backward,
                    WheelBlades::Straight,
                    WheelBlades::Forward,
                ] {
                    let mut one = asked(kind, Some(size));
                    one.hub = Some(hub);
                    one.blades = blades;
                    let mut tries = vec![(None, one.clone())];
                    for (option, own) in kind.options() {
                        let mut other = one.clone();
                        if own {
                            other.without.insert(option);
                        } else {
                            other.with.insert(option);
                        }
                        tries.push((Some(option), other));
                    }
                    for (option, one) in tries {
                        if let Err(e) = start(&one) {
                            wrong.push(format!(
                                "{kind:?} {size} {hub:?} {blades:?} {option:?}: {e}"
                            ));
                        }
                    }
                    if kind != FanKind::Blower {
                        break;
                    }
                }
            }
        }
        wrong
    }

    /// 1,680 starts, a thread for each size (W-269).
    #[test]
    fn every_kind_begins_as_a_fan_at_every_size_with_every_part() {
        let wrong: Vec<String> = std::thread::scope(|scope| {
            [
                25.0, 40.0, 60.0, 80.0, 92.0, 120.0, 140.0, 200.0, 500.0, 1200.0,
            ]
            .map(|size| scope.spawn(move || wrong_at(size)))
            .into_iter()
            .flat_map(|size| size.join().unwrap())
            .collect()
        });
        assert!(
            wrong.is_empty(),
            "{} wrong:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }

    #[test]
    fn a_rotor_without_a_frame_begins_with_its_own_diameter() {
        for size in [25.0, 113.0, 120.0, 900.0] {
            let mut one = asked(FanKind::Axial, Some(size));
            one.without.insert(FanOption::Housing);
            let started = start(&one).unwrap();
            assert_eq!(started.definition.diameter, size);
            assert!(started.definition.frame.is_none());
            let frame = started.full.frame.as_ref().unwrap().size;
            assert!(frame > size && frame < 1.2 * size, "{frame} round {size}");
        }
    }

    #[test]
    fn a_kept_value_stays_until_the_size_makes_it_impossible() {
        let mut one = asked(FanKind::Axial, Some(140.0));
        one.keep.insert("count".to_owned(), 9.0);
        one.keep.insert("mount.diameter".to_owned(), 60.0);
        let large = start(&one).unwrap();
        assert!(large.dropped.is_empty(), "{:?}", large.dropped);
        assert_eq!(large.definition.count, 9.0);
        assert_eq!(large.definition.mount.as_ref().unwrap().diameter, 60.0);
        one.size = Some(40.0);
        let small = start(&one).unwrap();
        assert_eq!(small.definition.count, 9.0);
        let dropped: Vec<&String> = small.dropped.keys().collect();
        assert_eq!(dropped, ["mount.diameter"]);
        assert!(small.definition.mount.unwrap().diameter < 40.0);
    }
}
