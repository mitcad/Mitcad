// SPDX-License-Identifier: MIT
//! The S-N curve (mitcad#6150): the fully reversed stress amplitude a
//! smooth, polished specimen in bending stands for a number of cycles, and
//! the part's curve made from it by the modifying factors of Shigley's
//! Mechanical Engineering Design, chapter 6 (11th edition; "Shigley" below).
//!
//! Both are lines between points in log cycles and log stress, as Shigley's
//! S-N line is (Eq. 6-12). The factors change the endurance limit only
//! (Eq. 6-17, the Marin equation), and the line from it to 10³ cycles is
//! drawn again: at N cycles between 10³ and 10⁶ the curve is multiplied by
//! the factors' product to the power (log N − 3) / 3, by all of it from 10⁶
//! on, and by none of it up to 10³. For the estimated curve that is Shigley's
//! own line; a measured curve is lowered the same way. The notch factor
//! divides the whole curve, more careful than dividing the endurance limit
//! alone.

/// Where the factors begin to act (cycles, log10) and where they act fully.
const FREE: f64 = 3.0;
const FULL: f64 = 6.0;

/// The surface finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// As the specimen: polished, or a curve measured on the part's own
    /// surface.
    Polished,
    Ground,
    /// Machined or cold drawn.
    Machined,
    HotRolled,
    AsForged,
}

impl Finish {
    /// `a` (MPa) and `b` of the finish factor a·Sut^b (Shigley Eq. 6-18,
    /// Table 6-2): the 11th edition's, then the 10th's, which was fitted to
    /// the older data.
    fn constants(self) -> Option<[(f64, f64); 2]> {
        match self {
            Self::Polished => None,
            Self::Ground => Some([(1.38, -0.067), (1.58, -0.085)]),
            Self::Machined => Some([(3.04, -0.217), (4.51, -0.265)]),
            Self::HotRolled => Some([(38.6, -0.650), (57.7, -0.718)]),
            Self::AsForged => Some([(54.9, -0.758), (272.0, -0.995)]),
        }
    }

    /// The factor for a tensile strength (MPa): the lower of the two
    /// editions', at most 1.
    pub fn factor(self, tensile: f64) -> f64 {
        self.constants().map_or(1.0, |fits| {
            fits.iter()
                .map(|(a, b)| a * tensile.powf(*b))
                .fold(1.0, f64::min)
        })
    }
}

/// The kind of loading that makes the stress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loading {
    Bending,
    /// Tension and compression.
    Axial,
    Torsion,
}

/// The share of parts that live at least as long as the curve says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reliability {
    P50,
    P90,
    P95,
    P99,
    P999,
    P9999,
}

impl Reliability {
    /// Each with its share in percent.
    pub const ALL: [(Self, f64); 6] = [
        (Self::P50, 50.0),
        (Self::P90, 90.0),
        (Self::P95, 95.0),
        (Self::P99, 99.0),
        (Self::P999, 99.9),
        (Self::P9999, 99.99),
    ];

    /// The share in percent.
    pub fn percent(self) -> f64 {
        Self::ALL
            .iter()
            .find(|(own, _)| *own == self)
            .map_or(50.0, |(_, percent)| *percent)
    }

    /// The one of a share in percent; none for another share.
    pub fn of_percent(percent: f64) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, own)| (own - percent).abs() < 1e-9)
            .map(|(reliability, _)| *reliability)
    }

    /// 1 − 0.08 z (Shigley chapter 6, the reliability factor): the
    /// endurance limit's standard deviation is 8 % of its mean, z the
    /// standard normal deviate of the share. 0.897 at 90 %, 0.814 at 99 %.
    pub fn factor(self) -> f64 {
        let deviate = match self {
            Self::P50 => 0.0,
            Self::P90 => 1.288,
            Self::P95 => 1.645,
            Self::P99 => 2.326,
            Self::P999 => 3.091,
            Self::P9999 => 3.719,
        };
        1.0 - 0.08 * deviate
    }
}

/// The largest diameter the size factor is known for (mm).
pub const MOST_DIAMETER: f64 = 254.0;

/// The size factor in bending and torsion of a round section of diameter `d`
/// (mm) that turns against the load (Shigley Eq. 6-19): 1.24 d^−0.107 up to
/// 51 mm, 1.51 d^−0.157 up to 254 mm. At most 1 (the specimen's 7.62 mm).
pub fn size_factor(d: f64) -> f64 {
    let factor = if d <= 51.0 {
        1.24 * d.powf(-0.107)
    } else {
        1.51 * d.powf(-0.157)
    };
    factor.min(1.0)
}

/// What makes the part weaker than the specimen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartFactors {
    pub finish: Finish,
    /// The diameter of a round section that is as strong (mm); none: the
    /// size is not counted.
    pub diameter: Option<f64>,
    pub loading: Loading,
    pub reliability: Reliability,
    /// The fatigue notch factor of a notch that is not modelled; 1: none.
    pub notch: f64,
}

impl PartFactors {
    /// The part is the specimen.
    pub fn none() -> Self {
        Self {
            finish: Finish::Polished,
            diameter: None,
            loading: Loading::Bending,
            reliability: Reliability::P50,
            notch: 1.0,
        }
    }

    /// The numbers of the factors for a material's tensile strength (MPa).
    /// `shear_counted`: the stress already counts a shear stress as √3 times
    /// itself (von Mises), so that torsion needs no factor of its own (as
    /// Shigley leaves it out for combined loading). Axial loading has no
    /// size effect (Eq. 6-20).
    pub fn values(&self, tensile: f64, shear_counted: bool) -> FactorValues {
        FactorValues {
            finish: self.finish.factor(tensile),
            size: match (self.loading, self.diameter) {
                (Loading::Axial, _) | (_, None) => 1.0,
                (_, Some(d)) => size_factor(d),
            },
            // Shigley Eq. 6-25.
            loading: match self.loading {
                Loading::Bending => 1.0,
                Loading::Axial => 0.85,
                Loading::Torsion if shear_counted => 1.0,
                Loading::Torsion => 0.59,
            },
            reliability: self.reliability.factor(),
            notch: self.notch,
            sheared: self.loading == Loading::Torsion && !shear_counted,
        }
    }
}

/// The factors' numbers: each multiplies the endurance limit, the notch
/// factor divides the whole curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FactorValues {
    pub finish: f64,
    pub size: f64,
    pub loading: f64,
    pub reliability: f64,
    pub notch: f64,
    /// The stress is a shear stress read as itself: the material's strengths
    /// in shear count, not those in a pull.
    pub sheared: bool,
}

/// A steel's strength in shear as a share of its tensile strength (Shigley
/// Eq. 6-58).
const SHEAR_TENSILE: f64 = 0.67;
/// Its yield strength in shear as a share of the one in a pull (Shigley Eq.
/// 5-21, by von Mises).
const SHEAR_YIELD: f64 = 0.577;

impl FactorValues {
    /// What the static strengths are multiplied by: the tensile strength,
    /// with it the curve up to 10³ cycles, and the yield strength.
    pub fn strengths(&self) -> [f64; 2] {
        if self.sheared {
            [SHEAR_TENSILE, SHEAR_YIELD]
        } else {
            [1.0, 1.0]
        }
    }

    /// The product that lowers the endurance limit, without the notch.
    pub fn product(&self) -> f64 {
        self.finish * self.size * self.loading * self.reliability
    }
}

/// The highest tensile strength the endurance limit grows with (MPa,
/// Shigley Eq. 6-10): over it the limit stays at 700 MPa.
const STRONGEST: f64 = 1400.0;

/// The share of the tensile strength a steel stands at 10³ cycles (Shigley
/// Eq. 6-11 and Fig. 6-23): 0.9 under the formula's range, and over it 0.77,
/// what the book's own solutions read off for a stronger steel.
pub fn thousand_cycle_share(tensile: f64) -> f64 {
    if tensile < 500.0 {
        0.9
    } else if tensile <= STRONGEST {
        1.06 - 4.1e-4 * tensile + 1.5e-7 * tensile * tensile
    } else {
        0.77
    }
}

/// The endurance limit of a steel specimen (MPa, Shigley Eq. 6-10).
pub fn steel_endurance_limit(tensile: f64) -> f64 {
    if tensile <= STRONGEST {
        0.5 * tensile
    } else {
        700.0
    }
}

/// A specimen's S-N curve.
#[derive(Clone, Debug, PartialEq)]
pub struct SnCurve {
    /// Cycles and stress amplitude (MPa), the cycles growing, the stress
    /// falling; two points or more.
    points: Vec<[f64; 2]>,
    /// The amplitude under which the specimen never breaks (MPa).
    limit: Option<f64>,
    /// Made from the tensile strength, not measured.
    estimated: bool,
}

impl SnCurve {
    /// A measured curve. Refused in words when it is none.
    pub fn new(points: Vec<[f64; 2]>, limit: Option<f64>) -> Result<Self, String> {
        check_points(&points, limit)?;
        if points.len() < 2 {
            return Err("an S-N curve needs two points or more".to_owned());
        }
        Ok(Self {
            points,
            limit,
            estimated: false,
        })
    }

    /// A steel's curve estimated from its tensile strength (MPa): from the
    /// tensile strength at the first load to `f` of it at 10³ cycles (the
    /// line Shigley's solutions draw for lives under 10³), and on to the
    /// endurance limit at 10⁶ (Eqs. 6-12 to 6-14).
    pub fn estimated_steel(tensile: f64) -> Result<Self, String> {
        if !(tensile.is_finite() && tensile > 0.0) {
            return Err("the tensile strength must be above zero".to_owned());
        }
        Self::estimated_with(tensile, steel_endurance_limit(tensile))
    }

    /// The same with a measured endurance limit (MPa) in the place of the
    /// estimated one.
    pub fn estimated_with(tensile: f64, limit: f64) -> Result<Self, String> {
        let points = vec![
            [1.0, tensile],
            [1e3, thousand_cycle_share(tensile) * tensile],
            [1e6, limit],
        ];
        if check_points(&points, Some(limit)).is_err() {
            return Err(
                "the endurance limit is too high for the tensile strength: no S-N curve can be \
                 estimated from them"
                    .to_owned(),
            );
        }
        Ok(Self {
            points,
            limit: Some(limit),
            estimated: true,
        })
    }

    pub fn estimated(&self) -> bool {
        self.estimated
    }

    pub fn points(&self) -> &[[f64; 2]] {
        &self.points
    }

    pub fn limit(&self) -> Option<f64> {
        self.limit
    }

    /// The specimen's own curve, for the chart.
    pub fn specimen(&self) -> PartCurve {
        self.lowered(1.0, 1.0, 1.0)
    }

    /// The part's curve.
    pub fn part(&self, factors: &FactorValues) -> PartCurve {
        let [strength, _] = factors.strengths();
        self.lowered(strength, factors.product(), factors.notch)
    }

    /// The curve with `strength` on it up to 10³ cycles, `product` on its
    /// endurance limit and all of it divided by `notch`.
    fn lowered(&self, strength: f64, product: f64, notch: f64) -> PartCurve {
        // The specimen's line in log cycles and log stress, with a point at
        // 10³ and at 10⁶, where the factors begin and end to act.
        let mut line: Vec<[f64; 2]> = self
            .points
            .iter()
            .map(|[n, s]| [n.log10(), s.log10()])
            .collect();
        if let Some(limit) = self.limit {
            // On to the endurance limit at the last slope, then level.
            let limit = limit.log10();
            let count = line.len();
            let last = line[count - 1];
            if last[1] > limit + 1e-12 {
                let slope = slope(line[count - 2], last);
                line.push([last[0] + (limit - last[1]) / slope, limit]);
            }
            let end = line[line.len() - 1][0];
            if end < FULL {
                line.push([FULL, limit]);
            }
        }
        for at in [FREE, FULL] {
            insert(&mut line, at);
        }
        let (short, long) = (strength.log10(), product.log10());
        let notch_log = notch.log10();
        for point in &mut line {
            let share = ((point[0] - FREE) / (FULL - FREE)).clamp(0.0, 1.0);
            point[1] += (1.0 - share) * short + share * long - notch_log;
        }
        let limit = self.limit.map(|limit| limit * product / notch);
        // Where the measured or estimated line comes down to its limit from.
        let falling = self.points[self.points.len() - 2][0].log10();
        PartCurve {
            under: limit.map(|limit| UnderLimit::of(&line, limit.log10(), falling)),
            line,
            limit,
        }
    }
}

/// The slope of the line through two points.
fn slope(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[1] - a[1]) / (b[0] - a[0])
}

/// Puts a point at `at` on the line, continued at its ends' slopes.
fn insert(line: &mut Vec<[f64; 2]>, at: f64) {
    if line.iter().any(|p| (p[0] - at).abs() < 1e-9) {
        return;
    }
    let after = line.iter().position(|p| p[0] > at).unwrap_or(line.len());
    let from = after.clamp(1, line.len() - 1) - 1;
    let value = line[from][1] + slope(line[from], line[from + 1]) * (at - line[from][0]);
    line.insert(after, [at, value]);
}

/// Why points and an endurance limit are no S-N curve, in words. No points
/// at all are a curve not given.
pub fn check_points(points: &[[f64; 2]], limit: Option<f64>) -> Result<(), String> {
    if points.iter().flatten().any(|v| !v.is_finite() || *v <= 0.0) {
        return Err(
            "the cycles and the stresses of an S-N curve must be numbers above zero".to_owned(),
        );
    }
    if points.iter().any(|p| p[0] < 1.0) {
        return Err("an S-N curve starts at one cycle or more".to_owned());
    }
    for pair in points.windows(2) {
        if pair[1][0] <= pair[0][0] {
            return Err("the cycles of an S-N curve must grow from point to point".to_owned());
        }
        if pair[1][1] >= pair[0][1] {
            return Err("the stress of an S-N curve must fall from point to point".to_owned());
        }
    }
    if let (Some(limit), Some(last)) = (limit, points.last())
        && limit > last[1]
    {
        return Err(
            "the endurance limit must not be above the last stress of the S-N curve".to_owned(),
        );
    }
    Ok(())
}

/// A curve's line under its endurance limit, for the cycles there that come
/// beside larger ones. Larger cycles start a crack, which the smaller ones
/// then drive on: the line goes on under the limit, less steeply than over
/// it. Over it `N ~ S^-k`, under it `N ~ S^-(2k-1)` (Haibach,
/// Betriebsfestigkeit; Zenner and Poeting, ICF10 paper 717, Figure 4).
#[derive(Clone, Copy, Debug, PartialEq)]
struct UnderLimit {
    /// Where the line meets the limit: log10 of the cycles and the stress.
    knee: [f64; 2],
    /// 2k - 1.
    exponent: f64,
}

impl UnderLimit {
    /// Under `line`, which comes down to `limit` from its point at `falling`
    /// cycles, or at 10³ when that is later: the part's factors begin to act
    /// there. Cycles and stress in log10.
    fn of(line: &[[f64; 2]], limit: f64, falling: f64) -> Self {
        let last = line[line.len() - 1];
        let knee = line.iter().copied().find(|p| p[1] <= limit + 1e-9);
        let knee = knee.unwrap_or(last);
        let start = if falling.max(FREE) < knee[0] - 1e-9 {
            falling.max(FREE)
        } else {
            falling
        };
        let start = line.iter().copied().find(|p| p[0] >= start - 1e-9);
        let k = -1.0 / slope(start.unwrap_or(line[0]), knee);
        Self {
            knee,
            // A line steeper than any metal's goes on as it is.
            exponent: (2.0 * k - 1.0).max(k),
        }
    }
}

/// A curve the lives are read from.
#[derive(Clone, Debug, PartialEq)]
pub struct PartCurve {
    /// log10 of the cycles and of the stress amplitude (MPa).
    line: Vec<[f64; 2]>,
    limit: Option<f64>,
    /// With a limit only.
    under: Option<UnderLimit>,
}

impl PartCurve {
    /// The amplitude under which it never breaks (MPa).
    pub fn limit(&self) -> Option<f64> {
        self.limit
    }

    /// Whether a fully reversed stress amplitude (MPa) is over the endurance
    /// limit. Without a limit every one is.
    pub fn over_limit(&self, amplitude: f64) -> bool {
        amplitude > self.limit.unwrap_or(0.0)
    }

    /// The cycles an amplitude is stood for where larger ones, over the
    /// endurance limit, come too: under the limit the line goes on at
    /// Haibach's slope.
    pub fn life_beside_larger(&self, amplitude: f64) -> f64 {
        match self.under {
            Some(under) if amplitude > 0.0 && !self.over_limit(amplitude) => {
                10f64.powf(under.knee[0] + under.exponent * (under.knee[1] - amplitude.log10()))
            }
            _ => self.life(amplitude),
        }
    }

    /// The cycles a fully reversed stress amplitude (MPa) is stood for when
    /// all cycles are equal: infinite on and under the endurance limit, and
    /// for no stress; 0 for one without bound. Past its ends the curve goes
    /// on at its slope.
    pub fn life(&self, amplitude: f64) -> f64 {
        if amplitude <= 0.0 || self.limit.is_some_and(|limit| amplitude <= limit) {
            return f64::INFINITY;
        }
        if !amplitude.is_finite() {
            return 0.0;
        }
        let stress = amplitude.log10();
        // The first part of the line that comes down to the stress; before
        // the first point its first part, after the last its last.
        let last = self.line.len() - 2;
        let at = (0..last)
            .find(|&i| stress >= self.line[i + 1][1])
            .unwrap_or(last);
        let [a, b] = [self.line[at], self.line[at + 1]];
        let slope = slope(a, b);
        if slope >= 0.0 {
            // The level part, met by the rounding of a stress just over the
            // limit.
            return 10f64.powf(a[0]);
        }
        10f64.powf(a[0] + (stress - a[1]) / slope)
    }

    /// The amplitude it stands for a number of cycles (MPa).
    pub fn strength(&self, cycles: f64) -> f64 {
        let at = cycles.log10();
        let after = self
            .line
            .iter()
            .position(|p| p[0] > at)
            .unwrap_or(self.line.len());
        let from = after.clamp(1, self.line.len() - 1) - 1;
        let [a, b] = [self.line[from], self.line[from + 1]];
        let value = 10f64.powf(a[1] + slope(a, b) * (at - a[0]));
        self.limit.map_or(value, |limit| value.max(limit))
    }

    /// The corners for a chart: cycles and stress amplitude (MPa).
    pub fn corners(&self) -> Vec<[f64; 2]> {
        self.line.iter().map(|p| p.map(|v| 10f64.powf(v))).collect()
    }
}
