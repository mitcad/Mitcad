// SPDX-License-Identifier: MIT
//! The drop of total pressure a path's laws give for a flow.
//!
//! - `pipe`: Darcy and Weisbach; 64/Re below Re 2300, Colebrook and White
//!   above 4000, a straight line of the friction factor between them.
//! - `local`: the coefficient given; without one, a bend by Weisbach
//!   (0.131 + 0.163 (d/r)^3.5 for 90°, in proportion to the angle), an
//!   expansion by Borda and Carnot, a contraction by 0.5 (1 - the areas'
//!   ratio), and cones by Crane TP 410. Another shape needs its
//!   coefficient.
//! - `kv`: the drop is 1 bar at Kv m³/h of a fluid of 1000 kg/m³.
//! - `curve`: the published points, scaled with the density.
//! - `mover`: see [`Machine`].

use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::GRAVITY;
use crate::block::{
    Block, Kv, KvPlace, Law, Local, Mover, Path, Points, Reference, Rise, Setting, SettingKind,
};
use crate::curve::Curve;
use crate::fluid::{Fluid, Medium};

/// What is set on a placed component: the setting of a pump with its set
/// value, the positions of valves, and the levels or pressures of stores.
/// What is left out is the component's default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// A pump's setting by its id, or `off`.
    pub setting: Option<String>,
    /// The set value, in the unit of the rise or in rpm.
    pub set: Option<f64>,
    pub positions: BTreeMap<String, KvPlace>,
    /// A store's level (mm above its datum) or pressure (kPa), by its id.
    pub stores: BTreeMap<String, f64>,
}

impl State {
    /// A pump at the setting `id`.
    pub fn at_setting(id: &str) -> Self {
        Self {
            setting: Some(id.to_owned()),
            ..Self::default()
        }
    }

    /// A pump at the setting `id` with its set value.
    pub fn with_set(id: &str, set: f64) -> Self {
        Self {
            set: Some(set),
            ..Self::at_setting(id)
        }
    }

    /// A valve at `position` of its position `id`.
    pub fn at_position(id: &str, position: f64) -> Self {
        Self {
            positions: BTreeMap::from([(id.to_owned(), KvPlace::Number(position))]),
            ..Self::default()
        }
    }
}

/// Why a path gives no number.
#[derive(Debug, Clone, PartialEq)]
pub struct Unknown {
    pub path: String,
    pub why: String,
}

/// What a pump or a fan does at its flow.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Duty {
    /// The rise of the total pressure, kPa.
    pub rise: f64,
    /// The rise in metres of the fluid.
    pub head: f64,
    /// W; None when the data give none.
    pub power: Option<f64>,
    /// Whether the power is worked out by the affinity laws instead of read
    /// from its curve.
    pub power_worked_out: bool,
    /// m; None when the data give none.
    pub npsh: Option<f64>,
}

fn area(diameter: f64) -> f64 {
    let d = diameter / 1000.0;
    PI / 4.0 * d * d
}

/// The velocity (m/s) of `flow` (m³/h) in a bore of `diameter` mm.
pub fn velocity(flow: f64, diameter: f64) -> f64 {
    flow / 3600.0 / area(diameter)
}

/// The flow (m³/h) at a velocity (m/s) in a bore of `diameter` mm.
pub fn flow_at_velocity(velocity: f64, diameter: f64) -> f64 {
    velocity * area(diameter) * 3600.0
}

/// The velocity pressure of 1 m³/h in a bore, kPa.
pub(crate) fn velocity_pressure(medium: &Medium, diameter: f64) -> f64 {
    let v = velocity(1.0, diameter);
    0.5 * medium.density * v * v / 1000.0
}

/// The friction factor of Darcy and Weisbach.
fn friction(reynolds: f64, roughness: f64) -> f64 {
    let turbulent = |re: f64| {
        // Colebrook and White, from the guess of Swamee and Jain.
        let guess = (roughness / 3.7 + 5.74 / re.powf(0.9)).log10();
        let mut root = -2.0 * guess;
        for _ in 0..30 {
            let next = -2.0 * (roughness / 3.7 + 2.51 * root / re).log10();
            let done = (next - root).abs() < 1e-14 * root;
            root = next;
            if done {
                break;
            }
        }
        1.0 / (root * root)
    };
    const LAMINAR: f64 = 2300.0;
    const TURBULENT: f64 = 4000.0;
    if reynolds <= LAMINAR {
        64.0 / reynolds
    } else if reynolds >= TURBULENT {
        turbulent(reynolds)
    } else {
        let t = (reynolds - LAMINAR) / (TURBULENT - LAMINAR);
        64.0 / LAMINAR + t * (turbulent(TURBULENT) - 64.0 / LAMINAR)
    }
}

/// The coefficient of a shape without one, with the note that says so; an
/// error for a shape this version has no formula for.
fn shape_coefficient(local: &Local) -> Result<(f64, &'static str), String> {
    match local.of.as_str() {
        "bend" => {
            let angle = local
                .angle
                .ok_or("it has neither a coefficient nor its angle")?;
            let radius = local
                .radius
                .ok_or("it has neither a coefficient nor its radius")?;
            let square = 0.131 + 0.163 * (local.diameter / radius).powf(3.5);
            Ok((
                square * angle.abs() / 90.0,
                "the loss of the bend is worked out by a formula",
            ))
        }
        "expansion" | "contraction" => {
            let other = local
                .diameter_to
                .ok_or("it has neither a coefficient nor its second diameter")?;
            let small = local.diameter.min(other);
            let areas = (small / local.diameter.max(other)).powi(2);
            let widens = local.of == "expansion";
            // Half the angle of a cone.
            let half = local
                .length
                .map(|length| ((local.diameter - other).abs() / 2.0 / length).atan());
            let steep = half.is_some_and(|h| h > 22.5_f64.to_radians());
            let zeta = match (widens, half) {
                (true, Some(h)) if !steep => 2.6 * h.sin() * (1.0 - areas).powi(2),
                (true, _) => (1.0 - areas).powi(2),
                (false, Some(h)) if !steep => 0.8 * h.sin() * (1.0 - areas),
                (false, Some(h)) => 0.5 * h.sin().sqrt() * (1.0 - areas),
                (false, None) => 0.5 * (1.0 - areas),
            };
            // The formulas go with the velocity in the smaller bore.
            let zeta = zeta * (local.diameter / small).powi(4);
            Ok(if widens {
                (zeta, "the loss of the expansion is worked out by a formula")
            } else {
                (
                    zeta,
                    "the loss of the contraction is worked out by a formula",
                )
            })
        }
        other => Err(format!(
            "it has no coefficient, and “{other}” is no shape this version has a formula for"
        )),
    }
}

/// The density a maker's points hold for.
fn reference_density(reference: &Reference) -> Result<f64, String> {
    if let Some(density) = reference.density {
        return Ok(density);
    }
    let fluid = Fluid::named(&reference.name).ok_or_else(|| {
        format!(
            "it was measured with “{}”, whose density is not given",
            reference.name
        )
    })?;
    let temperature = reference
        .temperature
        .ok_or("the temperature it was measured at is not given")?;
    fluid.at(temperature).map(|m| m.density)
}

/// A pump or a fan at its setting, with what turns its curve into kPa of
/// total pressure in the fluid.
#[derive(Debug, Clone)]
pub(crate) struct Machine {
    run: Run,
    /// kPa for one unit of the rise.
    unit: f64,
    /// The outlet's velocity pressure at 1 m³/h, kPa: a static rise leaves
    /// it out.
    outlet: f64,
    metre: f64,
    /// The fluid's density through the reference's, for the power.
    denser: f64,
}

#[derive(Debug, Clone)]
struct Fixed {
    rise: Curve,
    power: Option<Curve>,
    npsh: Option<Curve>,
}

#[derive(Debug, Clone)]
enum Run {
    /// A curve at a share of its own speed.
    Curve { fixed: Fixed, speed: f64 },
    /// Along a line while it is below the limit's curve, along the curve
    /// beyond. None: the curve all along.
    Held { limit: Fixed, line: Option<Line> },
}

/// From `still` at no flow to `set` at the flow `meets`, where it meets the
/// limit's curve; None: `set` at every flow.
#[derive(Debug, Clone, Copy)]
struct Line {
    still: f64,
    set: f64,
    meets: Option<f64>,
}

impl Line {
    fn at(&self, flow: f64) -> f64 {
        match self.meets {
            Some(meets) => self.still + (self.set - self.still) * (flow.max(0.0) / meets),
            None => self.set,
        }
    }
}

/// The points of a column that has them all; None when the maker gives
/// fewer than two.
fn column(flow: &[f64], values: &Option<Vec<Option<f64>>>) -> Result<Option<Curve>, String> {
    let Some(values) = values else {
        return Ok(None);
    };
    let (x, y): (Vec<f64>, Vec<f64>) = flow
        .iter()
        .zip(values)
        .filter_map(|(q, v)| Some((*q, (*v)?)))
        .unzip();
    if x.len() < 2 {
        return Ok(None);
    }
    Curve::new(&x, &y).map(Some)
}

fn fixed(
    points: &Points,
    power: &Option<Vec<Option<f64>>>,
    npsh: &Option<Vec<Option<f64>>>,
) -> Result<Fixed, String> {
    Ok(Fixed {
        rise: Curve::new(&points.flow, &points.value)?,
        power: column(&points.flow, power)?,
        npsh: column(&points.flow, npsh)?,
    })
}

impl Fixed {
    /// The largest flow at which the curve still gives `rise`; None when it
    /// gives less all along.
    fn flow_of(&self, rise: f64) -> Result<Option<f64>, String> {
        let [first, last] = self.rise.range();
        if self.rise.at(last) > rise {
            return Err("the set value is below the end of its limit's curve".to_owned());
        }
        const STEPS: u32 = 400;
        let place = |i: u32| first + (last - first) * f64::from(i) / f64::from(STEPS);
        let Some(i) = (0..=STEPS).rev().find(|i| self.rise.at(place(*i)) >= rise) else {
            return Ok(None);
        };
        let (mut low, mut high) = (place(i), place((i + 1).min(STEPS)));
        for _ in 0..80 {
            let middle = f64::midpoint(low, high);
            if self.rise.at(middle) >= rise {
                low = middle;
            } else {
                high = middle;
            }
        }
        Ok(Some(low))
    }
}

fn curve_of(mover: &Mover, id: &str) -> Result<(Fixed, Option<f64>), String> {
    let setting = find_setting(mover, id)?;
    match &setting.kind {
        SettingKind::Fixed {
            points,
            power,
            npsh,
            speed,
            ..
        } => Ok((fixed(points, power, npsh)?, *speed)),
        _ => Err(format!("its limit “{id}” has no curve")),
    }
}

fn find_setting<'a>(mover: &'a Mover, id: &str) -> Result<&'a Setting, String> {
    mover
        .settings
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("it has no setting “{id}”"))
}

fn set_value(state: &State, range: [f64; 2]) -> Result<f64, String> {
    let set = state.set.ok_or("its setting needs a set value")?;
    if (range[0]..=range[1]).contains(&set) {
        Ok(set)
    } else {
        Err(format!(
            "it cannot be set to {set}: it takes {} to {}",
            range[0], range[1]
        ))
    }
}

impl Machine {
    /// The mover at its setting; None when it stands (`off`).
    fn new(
        mover: &Mover,
        state: &State,
        medium: &Medium,
        outlet: Option<f64>,
    ) -> Result<Option<Self>, String> {
        let id = state.setting.as_deref().unwrap_or(&mover.default);
        if id == "off" {
            return Ok(None);
        }
        let run = match &find_setting(mover, id)?.kind {
            SettingKind::Fixed {
                points,
                power,
                npsh,
                ..
            } => Run::Curve {
                fixed: fixed(points, power, npsh)?,
                speed: 1.0,
            },
            SettingKind::Speed { limit } => {
                let (fixed, own) = curve_of(mover, limit)?;
                let own = own.ok_or("the speed of its limit's curve is not given")?;
                let range = mover.speeds.ok_or("its speeds are not given")?;
                Run::Curve {
                    fixed,
                    speed: set_value(state, range)? / own,
                }
            }
            SettingKind::ConstantPressure { range, limit } => {
                let set = set_value(state, *range)?;
                let (limit, _) = curve_of(mover, limit)?;
                let line = Line {
                    still: set,
                    set,
                    meets: None,
                };
                Run::Held {
                    limit,
                    line: Some(line),
                }
            }
            SettingKind::ProportionalPressure {
                range,
                limit,
                at_no_flow,
            } => {
                let set = set_value(state, *range)?;
                let (limit, _) = curve_of(mover, limit)?;
                let line = limit
                    .flow_of(set)?
                    .filter(|meets| *meets > 0.0)
                    .map(|meets| Line {
                        still: set * at_no_flow,
                        set,
                        meets: Some(meets),
                    });
                Run::Held { limit, line }
            }
        };
        let metre = medium.density * GRAVITY / 1000.0;
        let denser = medium.density / reference_density(&mover.fluid)?;
        Ok(Some(Self {
            run,
            unit: match mover.rise {
                Rise::Head => metre,
                Rise::Pressure => denser,
            },
            outlet: match (mover.is_static, outlet) {
                (false, _) => 0.0,
                (true, Some(bore)) => velocity_pressure(medium, bore),
                (true, None) => {
                    return Err(
                        "its rise is of the static pressure, and its outlet's bore is not given"
                            .to_owned(),
                    );
                }
            },
            metre,
            denser,
        }))
    }

    /// The rise in the unit it is written in.
    fn published(&self, flow: f64) -> f64 {
        match &self.run {
            Run::Curve { fixed, speed } => speed * speed * fixed.rise.at(flow / speed),
            Run::Held { limit, line } => {
                let most = limit.rise.at(flow);
                line.map_or(most, |line| most.min(line.at(flow)))
            }
        }
    }

    /// The rise of the total pressure, kPa.
    pub fn rise(&self, flow: f64) -> f64 {
        self.published(flow) * self.unit + self.outlet * flow * flow.abs()
    }

    /// Whether the flow is within what the maker published.
    fn covers(&self, flow: f64) -> bool {
        match &self.run {
            Run::Curve { fixed, speed } => fixed.rise.covers(flow / speed),
            Run::Held { limit, .. } => limit.rise.covers(flow),
        }
    }

    /// The share of the limit's speed at which its curve goes through a
    /// flow and a rise (the affinity laws).
    fn speed_through(limit: &Fixed, flow: f64, rise: f64) -> Option<f64> {
        let at = |speed: f64| speed * speed * limit.rise.at(flow / speed) - rise;
        let (mut low, mut high) = (0.05, 1.0);
        if at(high) < 0.0 || at(low) > 0.0 {
            return None;
        }
        for _ in 0..80 {
            let middle = f64::midpoint(low, high);
            if at(middle) >= 0.0 {
                high = middle;
            } else {
                low = middle;
            }
        }
        Some(high)
    }

    pub fn duty(&self, flow: f64) -> Duty {
        let rise = self.rise(flow);
        let (fixed, speed, worked_out) = match &self.run {
            Run::Curve { fixed, speed } => (fixed, Some(*speed), *speed != 1.0),
            Run::Held { limit, line } => {
                let held = line.is_some_and(|line| line.at(flow) < limit.rise.at(flow));
                if held {
                    let speed = Self::speed_through(limit, flow, self.published(flow));
                    (limit, speed, true)
                } else {
                    (limit, Some(1.0), false)
                }
            }
        };
        let read = |curve: &Option<Curve>, power: i32| {
            let (curve, speed) = (curve.as_ref()?, speed?);
            let there = flow / speed;
            curve
                .covers(there)
                .then(|| curve.at(there) * speed.powi(power))
        };
        let power = read(&fixed.power, 3).map(|p| p * self.denser);
        Duty {
            rise,
            head: rise / self.metre,
            power_worked_out: power.is_some() && worked_out,
            power,
            npsh: read(&fixed.npsh, 2),
        }
    }
}

/// One law made ready for a fluid and a state.
#[derive(Debug, Clone)]
enum Element {
    Pipe {
        diameter: f64,
        length: f64,
        roughness: f64,
        /// kPa of velocity pressure at 1 m³/h.
        pressure: f64,
        viscosity: f64,
    },
    /// kPa at 1 m³/h, with the square of the flow.
    Square(f64),
    /// Published points; `first` is the lowest flow the maker gives.
    Points {
        curve: Curve,
        first: f64,
        times: f64,
    },
    Machine(Box<Machine>),
}

impl Element {
    fn drop(&self, flow: f64) -> f64 {
        match self {
            Self::Pipe {
                diameter,
                length,
                roughness,
                pressure,
                viscosity,
            } => {
                let size = flow.abs();
                if size < 1e-12 {
                    return 0.0;
                }
                let speed = velocity(size, *diameter);
                let reynolds = speed * diameter / 1000.0 / (viscosity * 1e-6);
                friction(reynolds, roughness / diameter) * length / diameter
                    * pressure
                    * flow
                    * size
            }
            Self::Square(at_one) => at_one * flow * flow.abs(),
            Self::Points { curve, times, .. } => flow.signum() * times * curve.at(flow.abs()),
            Self::Machine(machine) => -machine.rise(flow),
        }
    }

    fn covers(&self, flow: f64) -> bool {
        match self {
            Self::Points { curve, first, .. } => {
                flow == 0.0 || (flow.abs() >= first * (1.0 - 1e-9) && curve.covers(flow.abs()))
            }
            Self::Machine(machine) => machine.covers(flow),
            _ => true,
        }
    }
}

/// A path made ready for a fluid and a state.
#[derive(Debug, Clone)]
pub(crate) struct Ready {
    elements: Vec<Element>,
    pub one_way: Option<f64>,
    /// Nothing flows: a Kv of 0 at its position.
    pub tight: bool,
    /// What the result has to say of it.
    pub notes: Vec<String>,
}

impl Ready {
    /// The drop of total pressure from its start to its end, kPa.
    pub fn drop(&self, flow: f64) -> f64 {
        self.one_way.unwrap_or(0.0) + self.elements.iter().map(|e| e.drop(flow)).sum::<f64>()
    }

    pub fn covers(&self, flow: f64) -> bool {
        self.elements.iter().all(|e| e.covers(flow))
    }

    pub fn machine(&self) -> Option<&Machine> {
        self.elements.iter().find_map(|e| match e {
            Element::Machine(machine) => Some(&**machine),
            _ => None,
        })
    }
}

/// kPa at 1 m³/h of a valve of `kv`.
fn valve(kv: f64, medium: &Medium) -> f64 {
    100.0 * medium.density / 1000.0 / (kv * kv)
}

/// A Kv at the state's position.
fn kv_at(kv: &Kv, block: &Block, state: &State) -> Result<f64, String> {
    let (by, places, values) = match kv {
        Kv::Fixed(kv) => return Ok(*kv),
        Kv::By { by, position, kv } => (by, position, kv),
    };
    let position = block
        .positions
        .iter()
        .find(|p| p.id == *by)
        .ok_or_else(|| format!("its position “{by}” is not among the component's"))?;
    let at = state
        .positions
        .get(by)
        .or(position.default.as_ref())
        .ok_or_else(|| format!("its position “{by}” is not set"))?;
    match at {
        KvPlace::Name(name) => places
            .iter()
            .position(|p| p == at)
            .map(|i| values[i])
            .ok_or_else(|| format!("its Kv at “{name}” is not given")),
        KvPlace::Number(at) => {
            let numbers: Option<Vec<f64>> = places
                .iter()
                .map(|p| match p {
                    KvPlace::Number(n) => Some(*n),
                    KvPlace::Name(_) => None,
                })
                .collect();
            let numbers = numbers.ok_or("its Kv is given by names, not by numbers")?;
            let curve = Curve::new(&numbers, values)?;
            if !curve.covers(*at) {
                return Err(format!("its Kv at {at} is not given"));
            }
            Ok(curve.at(*at).max(0.0))
        }
    }
}

/// The path's laws made ready.
pub(crate) fn ready(
    path: &Path,
    block: &Block,
    state: &State,
    medium: &Medium,
) -> Result<Ready, Unknown> {
    let unknown = |why: String| Unknown {
        path: path.id.clone(),
        why,
    };
    let laws = path.laws.as_ref().map_err(|why| unknown(why.clone()))?;
    let mut out = Ready {
        elements: Vec::with_capacity(laws.len()),
        one_way: path.one_way,
        tight: false,
        notes: Vec::new(),
    };
    for law in laws {
        let element = element(law, path, block, state, medium, &mut out).map_err(unknown)?;
        out.elements.extend(element);
    }
    Ok(out)
}

fn element(
    law: &Law,
    path: &Path,
    block: &Block,
    state: &State,
    medium: &Medium,
    out: &mut Ready,
) -> Result<Option<Element>, String> {
    let through = |kv: f64, out: &mut Ready| {
        if kv > 0.0 {
            Some(Element::Square(valve(kv, medium)))
        } else {
            out.tight = true;
            None
        }
    };
    Ok(match law {
        Law::Pipe {
            diameter,
            length,
            roughness,
        } => Some(Element::Pipe {
            diameter: *diameter,
            length: *length,
            roughness: *roughness,
            pressure: velocity_pressure(medium, *diameter),
            viscosity: medium.viscosity,
        }),
        Law::Local(local) => {
            let zeta = match local.zeta {
                Some(zeta) => zeta,
                None => {
                    let (zeta, note) = shape_coefficient(local)?;
                    out.notes.push(note.to_owned());
                    zeta
                }
            };
            Some(Element::Square(
                zeta * velocity_pressure(medium, local.diameter),
            ))
        }
        Law::Kv(kv) => through(kv_at(kv, block, state)?, out),
        Law::Curve {
            points,
            times,
            fluid,
        } => {
            let mut scale = *times;
            if let Some(fluid) = fluid {
                scale *= medium.density / reference_density(fluid)?;
                if fluid.name != medium.name {
                    let measured = &fluid.name;
                    out.notes.push(match Fluid::named(&medium.name) {
                        Some(Fluid::Water) => format!(
                            "its curve was measured with “{measured}”; it cannot be turned \
                             exactly into one of water"
                        ),
                        Some(Fluid::Air) => format!(
                            "its curve was measured with “{measured}”; it cannot be turned \
                             exactly into one of air"
                        ),
                        _ => format!(
                            "its curve was measured with “{measured}”; it cannot be turned \
                             exactly into one of {}",
                            medium.name
                        ),
                    });
                }
            }
            // No flow drops nothing: that point is added when the maker's
            // begin above it.
            let first = points.flow.first().copied().unwrap_or(0.0);
            let still = (first > 0.0).then_some(0.0);
            let with_still = |column: &[f64]| -> Vec<f64> {
                still.into_iter().chain(column.iter().copied()).collect()
            };
            Some(Element::Points {
                curve: Curve::new(&with_still(&points.flow), &with_still(&points.value))?,
                first,
                times: scale,
            })
        }
        Law::Mover(mover) => {
            let outlet = block.ends.get(&path.to).and_then(|end| end.bore);
            match Machine::new(mover, state, medium, outlet)? {
                Some(machine) => Some(Element::Machine(Box::new(machine))),
                None => {
                    let off = mover
                        .off
                        .as_ref()
                        .ok_or("what it lets through when it stands is not known")?;
                    through(kv_at(off, block, state)?, out)
                }
            }
        }
    })
}

/// The drop of total pressure (kPa) a path gives for a flow (m³/h), alone:
/// what `library check` prints for 1 m/s. A pump's is its rise, below 0.
pub fn drop_at(
    block: &Block,
    path: &Path,
    state: &State,
    medium: &Medium,
    flow: f64,
) -> Result<f64, Unknown> {
    let ready = ready(path, block, state, medium)?;
    if ready.tight {
        return Err(Unknown {
            path: path.id.clone(),
            why: "nothing flows through it at its position".to_owned(),
        });
    }
    Ok(ready.drop(flow))
}
