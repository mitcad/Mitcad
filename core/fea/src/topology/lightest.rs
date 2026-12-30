// SPDX-License-Identifier: MIT
//! The least material that carries the loads (mitcad#6645): what the
//! lightest shape ([`super::lightest_shape`]) and the lightest print
//! ([`super::infill::lightest`]) share.
//!
//! - **What is wanted** ([`Wanted`]): the lowest safety factor of every load
//!   case, and when given the largest displacement of the loaded faces.
//! - **The method:** the least volume whose stresses and displacement stay
//!   under their limits, by the method of moving asymptotes ([`super::mma`]).
//!   A shape's voxels have a limit each ([`super::local_limits`]). A print's
//!   are taken together: each limit as the logarithm of what is reached over
//!   what is allowed, whose slope does not grow with how far it is passed:
//!   the displacement goes with the inverse third power of a density and
//!   would else throw the next step far off. A step that passes a limit
//!   shortens the ones after it ([`Pace`], [`Descent`]).
//! - **The rounds** ([`Steering`]): the voxels' stresses are not the body's,
//!   so the body itself is analysed after each optimisation and decides.
//!   When it misses what is wanted the limits are tightened by the ratio,
//!   when it has clearly too much they are loosened, and the optimisation
//!   goes on from the design it has. With a design on either side the next
//!   limits lie between the two, by their logarithms. A print's voxels are
//!   fitted to it place by place instead ([`Steering::fitted`]).
//! - **Onto the limits** ([`onto_the_limits`]): a design's body comes out a
//!   little too weak or too strong whatever the voxels say. So each round's
//!   design is made evenly thicker or thinner (a shape by the level its
//!   surface is cut at, a print by its zones' densities), and its body
//!   analysed again, until it has between what is wanted and [`OVER`] more.
//!   A shape's surface then moves on place by place ([`super::growth`]).
//! - **The end:** at most [`MAX_ROUNDS`]; done when the lightest that held
//!   has that much and was nearly right from the start ([`NEAR`]), or when a
//!   round found nothing lighter than one before it that has. The lightest
//!   design that held is the result.
//! - **What it is not:** a proof. The optimisation finds a light structure,
//!   as every method that follows the slopes, not the lightest there is.

use mitcad_vec3::Vec3;

use super::grid::VoxelGrid;
use super::mma;
use crate::error::FeaError;

/// The most rounds of optimising and checking.
pub const MAX_ROUNDS: usize = 5;
/// How much more than what is wanted a result may have, as a share, before
/// it is made lighter.
pub const OVER: f64 = 0.05;
/// The safety factor wanted when none is given.
pub const DEFAULT_FACTOR: f64 = 2.0;
/// Where between the wanted and [`OVER`] more the next round aims, and where
/// the last one does when nothing has held yet.
pub(super) const AIM: f64 = 1.025;
const LAST_AIM: f64 = 1.06;
/// The most a limit moves in one round, as a factor.
const LARGEST_MOVE: f64 = 2.0;
/// How far off a design's own body may be from what is wanted, as a factor,
/// for its round to be the last: the thickness it was given evenly is then a
/// small part of it.
const NEAR: f64 = 1.1;
/// The most bodies of one round that are analysed.
const ANALYSES: usize = 5;
/// How much the limits are tightened after a body that could not be
/// analysed (one that fell apart carries nothing).
const AFTER_A_BROKEN_ONE: f64 = 0.8;
/// By how much less than a thinner one, as the logarithm, a body has whose mesh
/// has an unlucky place: a design thicker everywhere is not that much weaker.
const UNLUCKY: f64 = 0.1;
/// The objective's size, so that the limits' multipliers stay far below what
/// the method lets a limit be passed for.
pub(super) const OBJECTIVE: f64 = 10.0;
/// How far a limit may be passed by a design that has settled.
pub(super) const SETTLED_WITHIN: f64 = 1.01;
/// How far from a voxel's centre the nodes that speak for it lie, in voxels
/// along each axis: in it and a quarter voxel around it.
const SPEAKS_FOR: f64 = 0.75;
/// The P-norm's exponent of the loaded faces' displacements, as the
/// stresses'.
const NORM_EXPONENT: f64 = super::stress::NORM_EXPONENT;

/// What the lightest design must hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    /// The lowest safety factor of every load case.
    pub safety_factor: f64,
    /// The largest displacement of the loaded faces, mm; none: not limited.
    pub max_displacement: Option<f64>,
}

impl Wanted {
    /// Why it cannot be wanted, in words.
    pub fn check(&self) -> Result<(), String> {
        if !(self.safety_factor.is_finite() && self.safety_factor > 0.0) {
            return Err("the minimum safety factor must be positive".to_owned());
        }
        if self
            .max_displacement
            .is_some_and(|v| !(v.is_finite() && v > 0.0))
        {
            return Err("the largest displacement must be positive".to_owned());
        }
        Ok(())
    }

    /// How much of the factor and of the displacement `found` uses up: 1 is
    /// all, over it does not hold (the displacement 0 without a limit).
    pub fn used(&self, found: &Found) -> [f64; 2] {
        [
            self.safety_factor / found.lowest().max(1e-12),
            self.max_displacement
                .map_or(0.0, |limit| found.displacement / limit),
        ]
    }

    /// How many times what is wanted `found` has: under 1 it does not hold.
    pub fn margin(&self, found: &Found) -> f64 {
        let [factor, displacement] = self.used(found);
        1.0 / factor.max(displacement).max(1e-12)
    }

    /// Whether `found` holds what is wanted.
    pub fn held_by(&self, found: &Found) -> bool {
        self.margin(found) >= 1.0
    }
}

/// What the analysis of a body found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    /// The body's volume, mm³, or a print's mass, g.
    pub amount: f64,
    /// The lowest safety factor (outside the kept regions; a print's: its
    /// material's).
    pub factor: f64,
    /// A print's lowest factor of its layer adhesion.
    pub layer_factor: Option<f64>,
    /// The lowest safety factor in the kept regions, which the optimisation
    /// can change nothing in.
    pub kept_factor: Option<f64>,
    /// The largest displacement of the loaded faces, mm.
    pub displacement: f64,
}

impl Found {
    /// The factor that decides.
    pub fn lowest(&self) -> f64 {
        self.layer_factor
            .map_or(self.factor, |l| l.min(self.factor))
    }
}

/// A round: an optimisation and the analysis of its body.
#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    /// The design iterations taken.
    pub iterations: usize,
    /// Whether the design settled within them.
    pub settled: bool,
    /// The share of the design space, or the mean infill of a print.
    pub share: f64,
    /// What the body's analysis found, or why it could not be analysed.
    pub found: Result<Found, String>,
}

/// How the search ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightestEnd {
    /// With at most [`OVER`] more than wanted.
    Found,
    /// The search ended with a design that holds and has more to spare: after
    /// its last round, or as one hardly lighter does not hold.
    Rounds,
    /// The least that may be printed holds already: the settings decide, not
    /// the load.
    Least,
    /// The rounds ended and none of their designs holds.
    NotHeld,
    /// Stopped by the user.
    Stopped,
}

/// A load case's buckling.
#[derive(Clone, Debug, PartialEq)]
pub struct Buckling {
    pub load_case: String,
    /// How many times the loads the lowest mode takes; none: none was found
    /// in the loads' direction up to [`crate::modal::BUCKLING_SEARCH`], or it
    /// could not be worked out (`why`).
    pub multiplier: Option<f64>,
    /// Where that mode moves the most.
    pub place: Option<Vec3>,
    pub why: Option<String>,
}

/// How a search for the lightest design went.
#[derive(Clone, Debug, PartialEq)]
pub struct Lightest {
    pub wanted: Wanted,
    pub rounds: Vec<Round>,
    /// The round whose design is the result; none when it was stopped
    /// before a body was analysed.
    pub chosen: Option<usize>,
    pub end: LightestEnd,
    /// Per load case; empty for a print and where nothing was analysed.
    pub buckling: Vec<Buckling>,
}

impl Lightest {
    /// What the analysis of the result's body found.
    pub fn found(&self) -> Option<&Found> {
        self.rounds.get(self.chosen?)?.found.as_ref().ok()
    }

    /// Whether the result's own body holds what is wanted.
    pub fn holds(&self) -> bool {
        self.found().is_some_and(|f| self.wanted.held_by(f))
    }

    /// The load cases whose buckling multiplier is below the wanted factor.
    pub fn buckles(&self) -> impl Iterator<Item = &Buckling> {
        self.buckling
            .iter()
            .filter(|b| b.multiplier.is_some_and(|m| m < self.wanted.safety_factor))
    }

    /// The design of `rounds` to keep: the lightest that holds, else the one
    /// nearest to holding.
    pub fn best(wanted: &Wanted, rounds: &[Round]) -> Option<usize> {
        let found = |i: usize| rounds[i].found.as_ref().ok();
        let held = (0..rounds.len())
            .filter_map(|i| Some((i, found(i)?)))
            .filter(|(_, f)| wanted.held_by(f))
            .min_by(|a, b| a.1.amount.total_cmp(&b.1.amount));
        held.or_else(|| {
            (0..rounds.len())
                .filter_map(|i| Some((i, found(i)?)))
                .max_by(|a, b| wanted.margin(a.1).total_cmp(&wanted.margin(b.1)))
        })
        .map(|(i, _)| i)
        .or(rounds.len().checked_sub(1))
    }
}

/// A design's place between the voxels and its body: the logarithms of how
/// much of a limit the voxels and the body use.
type Point = (f64, f64);

/// The limits from round to round.
#[derive(Clone, Debug)]
pub struct Steering {
    limits: [f64; 2],
    points: [Vec<Point>; 2],
    held: bool,
    fitted: bool,
}

impl Default for Steering {
    fn default() -> Self {
        Self {
            limits: [1.0; 2],
            points: [Vec::new(), Vec::new()],
            held: false,
            fitted: false,
        }
    }
}

impl Steering {
    /// For designs whose voxels' strengths are fitted to the body's place by
    /// place after each round: how much the voxels use is then another
    /// measure in every round, so only the last design's says anything.
    pub fn fitted() -> Self {
        Self {
            fitted: true,
            ..Self::default()
        }
    }

    /// The first limits, by the design that the search starts from. It is
    /// full or the same everywhere, and its voxels are wrong in other places
    /// than an optimised design's, so that it is no side to look between.
    pub fn start(&mut self, voxels: [f64; 2], body: [f64; 2]) {
        self.learn(voxels, Some(body), false);
        self.points = [Vec::new(), Vec::new()];
        self.held = false;
    }

    /// How much of the wanted factor's stress and of the displacement the
    /// voxels may use in the next round.
    pub fn limits(&self) -> [f64; 2] {
        self.limits
    }

    /// Takes a round in: `voxels` is how much of each limit the voxels used,
    /// `body` how much the body did (none: it could not be analysed), `last`
    /// whether the round to come is the last. The next limits' largest
    /// change from what the voxels used, as a factor of at least 1.
    pub fn learn(&mut self, voxels: [f64; 2], body: Option<[f64; 2]>, last: bool) -> f64 {
        let Some(body) = body else {
            self.limits = self.limits.map(|l| l * AFTER_A_BROKEN_ONE);
            return 1.0 / AFTER_A_BROKEN_ONE;
        };
        self.held |= body.iter().all(|b| *b <= 1.0);
        let aim = if last && !self.held { LAST_AIM } else { AIM };
        let goal = -f64::ln(aim);
        let mut moved: f64 = 1.0;
        for (i, limit) in self.limits.iter_mut().enumerate() {
            // A displacement without a limit.
            if voxels[i] <= 0.0 || body[i] <= 0.0 {
                continue;
            }
            let point = (voxels[i].ln(), body[i].ln());
            let points = &mut self.points[i];
            if self.fitted && i == 0 {
                points.clear();
            }
            points.push(point);
            let under = points
                .iter()
                .filter(|p| p.1 <= goal)
                .max_by(|a, b| a.1.total_cmp(&b.1));
            let over = points
                .iter()
                .filter(|p| p.1 > goal)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let next = match (under, over) {
                (Some(u), Some(o)) if o.0 > u.0 + 1e-9 => {
                    u.0 + (goal - u.1) * (o.0 - u.0) / (o.1 - u.1)
                }
                _ => point.0 + goal - point.1,
            };
            let most = LARGEST_MOVE.ln();
            let step = (next - point.0).clamp(-most, most);
            *limit = (point.0 + step).exp();
            moved = moved.max(step.abs().exp());
        }
        moved
    }
}

/// The one number by which a design is made evenly heavier: where it begins,
/// how far it goes, and by about how much the logarithm of what the body has
/// over what is wanted grows with it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Thickness {
    pub start: f64,
    pub range: [f64; 2],
    pub slope: f64,
    /// Between which logarithms of what the body has over what is wanted no
    /// other one is looked for.
    pub enough: [f64; 2],
    /// The logarithm of what a body has over what is wanted under which it has
    /// fallen apart: how little it has then says nothing of how much thicker it
    /// has to be.
    pub apart: f64,
}

/// Between what is wanted and [`OVER`] more, as [`Thickness::enough`].
pub(super) fn on_the_limits() -> [f64; 2] {
    [0.0, OVER.ln_1p()]
}

impl Thickness {
    /// The next one to analyse after `points`, each a thickness with the
    /// logarithm of what the body had over what is wanted, none of which is
    /// at `goal`: on the line between the thinnest that has enough and the
    /// thickest thinner one that has not, the end that stays drawn nearer
    /// (the Illinois method: M. Dowell and P. Jarratt, "A modified regula
    /// falsi method for computing the root of an equation", BIT 11, 1971), as
    /// a design has far more than it needs once its thin members have closed;
    /// by the slope while there is one side only.
    fn next(&self, points: &[(f64, f64)], goal: f64) -> f64 {
        let enough = points
            .iter()
            .filter(|p| p.1 >= goal)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let mut short: Vec<&(f64, f64)> = points
            .iter()
            .filter(|p| p.1 < goal && enough.is_none_or(|e| p.0 < e.0))
            .collect();
        short.sort_by(|a, b| b.0.total_cmp(&a.0));
        let next = match (enough, short.as_slice()) {
            (Some(e), [s, ..]) => {
                let held = |p: &(f64, f64)| p.1 >= goal;
                let last = points.last().is_some_and(held);
                // How many of the last lay on the same side.
                let run = points.iter().rev().take_while(|p| held(p) == last);
                let nearer = 0.5f64.powi(run.count() as i32 - 1);
                let (mut below, mut above) = (goal - s.1, e.1 - goal);
                if last {
                    below *= nearer;
                } else {
                    above *= nearer;
                }
                let share = (below / (below + above).max(1e-12)).clamp(0.1, 0.9);
                s.0 + share * (e.0 - s.0)
            }
            (Some(e), []) => e.0 + (goal - e.1) / self.slope,
            // Two that are too thin show the slope themselves.
            (None, [a, b, ..]) => {
                let slope = (a.1 - b.1) / (a.0 - b.0).max(1e-9);
                a.0 + (goal - a.1) / slope.clamp(self.slope / 3.0, self.slope * 3.0)
            }
            (None, [s]) => s.0 + (goal - s.1) / self.slope,
            (None, []) => self.start,
        };
        next.clamp(self.range[0], self.range[1])
    }
}

/// A round's design with its body's analysis.
pub(super) struct Checked<D> {
    /// The lightest thickness of it that holds, else the one nearest to
    /// holding.
    pub design: D,
    pub found: Result<Found, String>,
    /// How much of each limit the body used that the rounds are steered by
    /// (none: it could not be analysed): a print's as it was optimised, a
    /// shape's as it has grown.
    pub own: Option<[f64; 2]>,
}

/// Whether what one body was found to have is better than what another was:
/// lighter of two that hold, else nearer to holding.
pub(super) fn better(
    wanted: &Wanted,
    one: &Result<Found, String>,
    other: &Result<Found, String>,
) -> bool {
    match (one, other) {
        (Ok(a), Ok(b)) if wanted.held_by(a) && wanted.held_by(b) => a.amount < b.amount,
        (Ok(a), Ok(b)) => wanted.margin(a) > wanted.margin(b),
        (Ok(_), Err(_)) => true,
        (Err(_), _) => false,
    }
}

/// Analyses a design's body, and the bodies of the design made evenly thicker
/// or thinner until one has enough and not too much ([`Thickness::enough`]): at
/// most [`ANALYSES`]. `analyse` gives the design of a thickness with what its
/// body's analysis found, or why it could not be analysed; `known` is that of
/// the first thickness when it has been analysed already.
pub(super) fn onto_the_limits<D>(
    wanted: &Wanted,
    thickness: Thickness,
    known: Option<(D, Result<Found, String>)>,
    analyse: &mut dyn FnMut(f64) -> Result<(D, Result<Found, String>), FeaError>,
) -> Result<Checked<D>, FeaError> {
    let goal = AIM.ln();
    let mut at = thickness.start;
    let (design, found) = match known {
        Some(known) => known,
        None => analyse(at)?,
    };
    let own = found.as_ref().ok().map(|f| wanted.used(f));
    let mut points: Vec<(f64, f64)> = Vec::with_capacity(ANALYSES);
    let margin = |found: &Result<Found, String>| {
        let has = wanted.margin(found.as_ref().ok()?).ln();
        (has >= thickness.apart).then_some(has)
    };
    // Fallen apart or not meshed: as far too thin.
    let has = |found: &Result<Found, String>| margin(found).unwrap_or(AFTER_A_BROKEN_ONE.ln());
    points.push((at, has(&found)));
    // Such a one never has enough.
    let mut analysed = margin(&found).is_some();
    // Those that could be judged.
    let mut judged: Vec<(f64, f64)> = margin(&found).map(|has| (at, has)).into_iter().collect();
    let mut best = (design, found);
    while points.len() < ANALYSES {
        let last = points[points.len() - 1].1;
        if analysed && (thickness.enough[0]..=thickness.enough[1]).contains(&last) {
            break;
        }
        let next = thickness.next(&points, goal);
        // At the end of the range, or no other design.
        if points.iter().any(|p| (p.0 - next).abs() < 1e-3) {
            break;
        }
        at = next;
        let (design, found) = analyse(at)?;
        // An unlucky mesh says nothing of how much thicker it has to be: taken
        // for as strong as the thinner one, it does not send the next far off.
        let thinner = judged.iter().filter(|p| p.0 < at).map(|p| p.1);
        let least = thinner
            .reduce(f64::max)
            .filter(|least| has(&found) < least - UNLUCKY);
        points.push((at, least.unwrap_or_else(|| has(&found))));
        analysed = margin(&found).is_some() && least.is_none();
        judged.extend(margin(&found).map(|has| (at, has)));
        if better(wanted, &found, &best.1) {
            best = (design, found);
        }
    }
    Ok(Checked {
        design: best.0,
        found: best.1,
        own,
    })
}

/// How much of its strength a body uses at each voxel for the wanted factor,
/// by the largest of its mesh's nodes that speak for the voxel (their lowest
/// safety factors in `factors`; one of `cap` or more carries nothing to speak
/// of); none where there is no such node.
pub(super) fn uses_there(
    grid: &VoxelGrid,
    nodes: &[Vec3],
    factors: &[f64],
    wanted: f64,
    cap: f64,
) -> Vec<Option<f64>> {
    let mut uses: Vec<Option<f64>> = vec![None; grid.cell_count()];
    for (p, &factor) in nodes.iter().zip(factors) {
        if factor >= cap {
            continue;
        }
        let used = wanted / factor.max(1e-12);
        // The voxels whose centre is near enough, along each axis.
        let range = |d: usize| {
            let at = (p[d] - grid.origin[d]) / grid.size - 0.5;
            let from = (at - SPEAKS_FOR - 1e-9).ceil().max(0.0) as usize;
            let to = (at + SPEAKS_FOR + 1e-9).floor() + 1.0;
            from..(to.max(0.0) as usize).min(grid.cells[d])
        };
        for k in range(2) {
            for j in range(1) {
                for i in range(0) {
                    let slot = &mut uses[grid.cell_index([i, j, k])];
                    *slot = Some(slot.map_or(used, |most| most.max(used)));
                }
            }
        }
    }
    uses
}

/// How far a variable may move, by whether the last steps kept the limits.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    now: f64,
    most: f64,
}

impl Pace {
    pub fn new(most: f64) -> Self {
        Self { now: most, most }
    }

    /// The move limit after an analysis whose worst limit is used up by
    /// `worst`: shorter where one is passed by more than 3 %, longer again
    /// where none is.
    pub fn after(&mut self, worst: f64) -> f64 {
        self.now = if worst > 1.03 {
            (0.6 * self.now).max((0.1 * self.most).min(0.02))
        } else {
            (1.15 * self.now).min(self.most)
        };
        self.now
    }
}

/// What an analysed design uses of each limit and how much material it has,
/// each with its derivatives to the variables.
pub(super) struct Reached {
    /// The largest stress and displacement over what is wanted.
    pub used: [f64; 2],
    /// Their P-norms over what is wanted, and the norms' derivatives.
    pub norms: [f64; 2],
    pub slopes: [Vec<f64>; 2],
    /// The material as a share of the most there may be.
    pub volume: f64,
    pub volume_slope: Vec<f64>,
}

/// The steps towards less material under the limits.
pub(super) struct Descent {
    constraints: usize,
    variables: usize,
    convexity: f64,
    method: mma::Mma,
    pace: Pace,
    /// Each limit's largest value over its P-norm, taken in halves.
    scales: [Option<f64>; 2],
}

impl Descent {
    /// For so many variables of a design of `voxels` voxels.
    pub fn new(variables: usize, voxels: usize, wanted: &Wanted) -> Self {
        let constraints = 1 + usize::from(wanted.max_displacement.is_some());
        let convexity = OBJECTIVE / voxels.max(1) as f64;
        Self {
            constraints,
            variables,
            convexity,
            method: mma::Mma::new(variables, constraints).with_convexity(convexity),
            pace: Pace::new(1.0),
            scales: [None; 2],
        }
    }

    /// Begins a round with the move limit `most`.
    pub fn restart(&mut self, most: f64) {
        self.method =
            mma::Mma::new(self.variables, self.constraints).with_convexity(self.convexity);
        self.pace = Pace::new(most);
    }

    /// How much of the tighter limit is used, 1 all of it.
    pub fn worst(&self, used: [f64; 2], limits: [f64; 2]) -> f64 {
        (0..self.constraints)
            .map(|i| used[i] / limits[i])
            .fold(0.0, f64::max)
    }

    /// The variables after `x`, whose design is `at`; `fine` is the move
    /// limit of a design that is settling, taken while the limits hold.
    pub fn next(
        &mut self,
        x: &[f64],
        at: &Reached,
        limits: [f64; 2],
        fine: Option<f64>,
    ) -> Vec<f64> {
        let worst = self.worst(at.used, limits);
        let paced = self.pace.after(worst);
        let move_limit = match fine {
            Some(fine) if worst < 1.02 => paced.min(fine),
            _ => paced,
        };
        // Each limit as ln(used / limit) ≤ 0, its P-norm scaled to the
        // largest value.
        let mut values = Vec::with_capacity(self.constraints);
        let mut slopes: Vec<Vec<f64>> = Vec::with_capacity(self.constraints);
        for i in 0..self.constraints {
            let norm = at.norms[i].max(1e-300);
            let ratio = if at.used[i] > 0.0 {
                at.used[i] / norm
            } else {
                1.0
            };
            let scale = self.scales[i].map_or(ratio, |last| 0.5 * (ratio + last));
            self.scales[i] = Some(scale);
            values.push((scale * norm / limits[i]).ln());
            slopes.push(at.slopes[i].iter().map(|v| v / norm).collect());
        }
        let objective: Vec<f64> = at.volume_slope.iter().map(|v| OBJECTIVE * v).collect();
        let functions: Vec<mma::Function> = values
            .iter()
            .zip(&slopes)
            .map(|(&value, gradient)| mma::Function { value, gradient })
            .collect();
        self.method.update(
            x,
            &mma::Function {
                value: OBJECTIVE * at.volume,
                gradient: &objective,
            },
            &functions,
            move_limit,
        )
    }
}

/// Designs that are optimised under limits and then checked by their body:
/// a shape of a design space, or a print of one wall loop count.
pub(super) trait Candidates {
    /// A design with what is kept of its analysis.
    type Design;

    /// Optimises on from the design there is under `limits`, the share of
    /// what is wanted that the voxels may use; `moved` is by how much the
    /// limits changed (none: the first round). Whether the design settled.
    fn optimise(
        &mut self,
        limits: [f64; 2],
        moved: Option<f64>,
        round: usize,
    ) -> Result<bool, FeaError>;

    /// The design iterations of every round so far.
    fn iterations(&self) -> usize;

    /// What the voxels of the last design use of each limit.
    fn used(&self) -> [f64; 2];

    /// The last design's share of the design space, or its mean infill.
    fn share(&self) -> f64;

    /// What the voxels say of the last design.
    fn by_the_voxels(&self) -> Found;

    /// The last design brought onto its limits ([`onto_the_limits`]); an error
    /// when it was stopped.
    fn check(&mut self, settled: bool) -> Result<Checked<Self::Design>, FeaError>;

    /// The last design without an analysis.
    fn unchecked(&mut self) -> Self::Design;

    /// Whether no further round begins once a design holds: enough bodies were
    /// analysed, or one hardly lighter than the last round's does not hold.
    fn enough_tried(&self) -> bool {
        false
    }
}

/// The rounds of optimising and checking (see the module). `rounds` and
/// `kept` hold what was checked before them.
pub(super) fn search<S: Candidates>(
    designs: &mut S,
    wanted: &Wanted,
    mut steering: Steering,
    mut rounds: Vec<Round>,
    mut kept: Option<(usize, S::Design)>,
) -> Result<(Lightest, S::Design), FeaError> {
    let mut end = LightestEnd::Rounds;
    let mut moved = None;
    let given = rounds.len();
    let enough = |found: &Found| (1.0..=1.0 + OVER).contains(&wanted.margin(found));
    for index in 0..MAX_ROUNDS {
        let before = designs.iterations();
        let checked = designs
            .optimise(steering.limits(), moved, index + 1)
            .and_then(|settled| Ok((settled, designs.check(settled)?)));
        let (settled, Checked { design, found, own }) = match checked {
            Ok(checked) => checked,
            Err(FeaError::Cancelled) => {
                end = LightestEnd::Stopped;
                // Before the first body there is only its design.
                if kept.is_none() {
                    if designs.iterations() == 0 {
                        return Err(FeaError::Cancelled);
                    }
                    let factor = designs.by_the_voxels().lowest();
                    rounds.push(Round {
                        iterations: designs.iterations() - before,
                        settled: false,
                        share: designs.share(),
                        found: Err(format!(
                            "stopped before it was checked: by its voxels it has a safety factor of {} of the {} wanted",
                            figures(factor),
                            figures(wanted.safety_factor)
                        )),
                    });
                    kept = Some((rounds.len() - 1, designs.unchecked()));
                }
                break;
            }
            Err(e) => return Err(e),
        };
        rounds.push(Round {
            iterations: designs.iterations() - before,
            settled,
            share: designs.share(),
            found: found.clone(),
        });
        let best = Lightest::best(wanted, &rounds) == Some(rounds.len() - 1);
        let done = if best {
            kept = Some((rounds.len() - 1, design));
            // One that was far from its limits is optimised again under
            // other ones: thicker evenly is not thicker where it is needed.
            found.as_ref().is_ok_and(enough)
                && own.is_some_and(|[factor, displacement]| {
                    (1.0 / NEAR..=NEAR).contains(&factor.max(displacement))
                })
        } else {
            // Nothing lighter than a round before it. (The design a search
            // starts from is no round of it.)
            kept.as_ref().is_some_and(|(chosen, _)| {
                *chosen >= given && rounds[*chosen].found.as_ref().is_ok_and(enough)
            })
        };
        if done {
            end = LightestEnd::Found;
            break;
        }
        if designs.enough_tried()
            && rounds
                .iter()
                .any(|round| round.found.as_ref().is_ok_and(|f| wanted.held_by(f)))
        {
            break;
        }
        moved = Some(steering.learn(designs.used(), own, index + 2 == MAX_ROUNDS));
    }
    let (chosen, design) = kept.ok_or(FeaError::Cancelled)?;
    let mut lightest = Lightest {
        wanted: *wanted,
        rounds,
        chosen: Some(chosen),
        end,
        buckling: Vec::new(),
    };
    if end != LightestEnd::Stopped
        && let Some(found) = lightest.found()
    {
        // The lightest may be another round's than the last.
        let margin = wanted.margin(found);
        lightest.end = if margin < 1.0 {
            LightestEnd::NotHeld
        } else if margin <= 1.0 + OVER {
            LightestEnd::Found
        } else {
            LightestEnd::Rounds
        };
    } else if end != LightestEnd::Stopped {
        lightest.end = LightestEnd::NotHeld;
    }
    Ok((lightest, design))
}

/// The displacements of the loaded faces of a design: the largest, their
/// P-norm over every load case, and per load case the norm's derivatives to
/// the displacements (the adjoint solve's load).
pub struct DisplacementMeasure {
    pub max: f64,
    pub norm: f64,
    pub loads: Vec<Vec<f64>>,
}

/// The nodes a load case loads.
fn loaded(forces: &[f64]) -> impl Iterator<Item = usize> + '_ {
    let largest = forces.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    (0..forces.len() / 3).filter(move |&n| {
        forces[3 * n..3 * n + 3]
            .iter()
            .any(|v| v.abs() > 1e-12 * largest)
    })
}

/// The nodes that a load case loads, each with its part in how far they move
/// at the most, as [`displacement`] weighs them. The parts add up to 1.
pub(super) fn farthest(forces: &[f64], u: &[f64]) -> Vec<(usize, f64)> {
    let most = loaded(forces).map(|n| size(u, n)).fold(0.0, f64::max);
    if most <= 0.0 {
        return Vec::new();
    }
    let part = |n: usize| (size(u, n) / most).powf(NORM_EXPONENT - 1.0);
    let sum: f64 = loaded(forces).map(part).sum();
    loaded(forces).map(|n| (n, part(n) / sum)).collect()
}

fn size(u: &[f64], node: usize) -> f64 {
    let v = &u[3 * node..3 * node + 3];
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Measures the displacements of the nodes each load case loads.
pub fn displacement(forces: &[Vec<f64>], displacements: &[Vec<f64>]) -> DisplacementMeasure {
    let cases = || forces.iter().zip(displacements);
    let max = cases()
        .flat_map(|(f, u)| loaded(f).map(move |n| size(u, n)))
        .fold(0.0, f64::max);
    if max <= 0.0 {
        return DisplacementMeasure {
            max: 0.0,
            norm: 0.0,
            loads: displacements.iter().map(|u| vec![0.0; u.len()]).collect(),
        };
    }
    let p = NORM_EXPONENT;
    let sum: f64 = cases()
        .flat_map(|(f, u)| loaded(f).map(move |n| (size(u, n) / max).powf(p)))
        .sum();
    let norm = max * sum.powf(1.0 / p);
    let loads = cases()
        .map(|(f, u)| {
            let mut load = vec![0.0; u.len()];
            for n in loaded(f) {
                let moved = size(u, n);
                if moved > 0.0 {
                    let weight = (moved / norm).powf(p - 1.0) / moved;
                    for c in 3 * n..3 * n + 3 {
                        load[c] = weight * u[c];
                    }
                }
            }
            load
        })
        .collect();
    DisplacementMeasure { max, norm, loads }
}

/// Three figures of a value, for a message.
fn figures(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return "0".to_owned();
    }
    let digits = (2 - value.abs().log10().floor() as i32).clamp(0, 9) as usize;
    let text = format!("{value:.digits$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// What is said of a design that had not settled when its iterations ended,
/// whatever its target.
pub const NOT_SETTLED: &str = "the design had not settled when its iterations ended, so more iterations may find a better one";

/// What is said of every lightest print.
pub const PRINT_ESTIMATE: &str = "the infill's strength is an estimate from published tests: print the part and test it where it matters";

impl Lightest {
    /// Whether the displacement and not the safety factor decides.
    fn moved_decides(&self, found: &Found) -> bool {
        let [factor, displacement] = self.wanted.used(found);
        displacement > factor
    }

    /// How the search ended, in words: of a print when `print`, else of a
    /// shape. Never the lightest one when it does not hold or the search was
    /// stopped.
    pub fn message(&self, print: bool) -> String {
        let Some(found) = self.found() else {
            let why = self
                .chosen
                .and_then(|i| self.rounds.get(i)?.found.as_ref().err())
                .map_or("the search was stopped", String::as_str);
            return if print {
                format!("the print is not known to hold: {why}")
            } else {
                format!("the shape is not known to hold: {why}")
            };
        };
        let by_move = self.moved_decides(found);
        // What it has and what is wanted; never rounded up to that. (A
        // displacement is shown beside the sentence, in the reader's unit.)
        let lowest = found.lowest();
        let has = figures(if lowest < self.wanted.safety_factor {
            (lowest * 100.0).floor() / 100.0
        } else {
            lowest
        });
        let wanted = figures(self.wanted.safety_factor);
        let stopped = self.end == LightestEnd::Stopped;
        match (self.wanted.held_by(found), stopped, by_move, print) {
            (false, _, false, false) => format!(
                "the shape does not hold: its lowest safety factor is {has} of the {wanted} wanted; more iterations or smaller voxels may find one that does"
            ),
            (false, _, true, false) => {
                "the shape does not hold: its loaded faces move more than allowed; more iterations or smaller voxels may find one that does".to_owned()
            }
            (false, _, false, true) => format!(
                "the print does not hold: its lowest safety factor is {has} of the {wanted} wanted; allow more wall loops or a higher infill"
            ),
            (false, _, true, true) => {
                "the print does not hold: its loaded faces move more than allowed; allow more wall loops or a higher infill".to_owned()
            }
            (true, true, _, false) => {
                "stopped: this shape holds, but a lighter one may be found: Solve looks on".to_owned()
            }
            (true, true, _, true) => {
                "stopped: this print holds, but a lighter one may be found: Solve looks on".to_owned()
            }
            (true, false, _, _) => self.held_message(print, by_move, &has, &wanted),
        }
    }

    /// What is said of a design that holds and was looked for to the end.
    fn held_message(&self, print: bool, by_move: bool, has: &str, wanted: &str) -> String {
        match (self.end, by_move, print) {
            (LightestEnd::Least, ..) => {
                "the lowest infill with the fewest wall loops already holds, so the print settings and not the loads decide: allow less infill or fewer wall loops for a lighter print".to_owned()
            }
            (LightestEnd::Rounds, false, false) => format!(
                "the shape holds with more to spare than wanted, a lowest safety factor of {has} for {wanted}: more iterations or smaller voxels may find a lighter one"
            ),
            (LightestEnd::Rounds, true, false) => {
                "the shape holds with more to spare than wanted, its loaded faces move less than allowed: more iterations or smaller voxels may find a lighter one".to_owned()
            }
            (LightestEnd::Rounds, false, true) => format!(
                "the print holds with more to spare than wanted, a lowest safety factor of {has} for {wanted}: more iterations or smaller voxels may find a lighter one"
            ),
            (LightestEnd::Rounds, true, true) => {
                "the print holds with more to spare than wanted, its loaded faces move less than allowed: more iterations or smaller voxels may find a lighter one".to_owned()
            }
            (_, false, false) => format!(
                "the shape holds: its lowest safety factor is {has}, wanted is {wanted}"
            ),
            (_, true, false) => {
                "the shape holds: its loaded faces move as far as allowed and no further".to_owned()
            }
            (_, false, true) => format!(
                "the print holds: its lowest safety factor is {has}, wanted is {wanted}"
            ),
            (_, true, true) => {
                "the print holds: its loaded faces move as far as allowed and no further".to_owned()
            }
        }
    }
}

impl Buckling {
    /// What is to be said of a load case's buckling where `wanted` is the
    /// safety factor: below it a thin member gives way sideways before the
    /// material does. Nothing where it is not below.
    pub fn message(&self, wanted: f64) -> Option<String> {
        let case = &self.load_case;
        match (self.multiplier, &self.why) {
            (Some(multiplier), _) if multiplier < wanted => Some(format!(
                "a thin member can buckle in {case} at {} times the loads, below the safety factor {} wanted: a larger Smallest Member makes thicker members",
                figures(multiplier),
                figures(wanted)
            )),
            (None, Some(why)) => Some(format!(
                "whether a thin member buckles in {case} was not worked out: {why}"
            )),
            _ => None,
        }
    }
}

/// Why even all the material allowed does not hold, with what it reaches:
/// `found` of the full design space, or of a print at its densest.
pub fn too_weak(wanted: &Wanted, found: &Found, print: bool) -> FeaError {
    let [factor, displacement] = wanted.used(found);
    let limit = wanted.max_displacement.unwrap_or(0.0);
    FeaError::Setup(match (print, factor >= displacement) {
        (false, true) => format!(
            "the whole design space does not carry the loads: its lowest safety factor is {} of the {} wanted; make the design space larger, take a stronger material or lower the factor",
            figures(found.lowest()),
            figures(wanted.safety_factor)
        ),
        (false, false) => format!(
            "the whole design space moves too far under the loads: {}\u{a0}mm of the {}\u{a0}mm allowed; make the design space larger, take a stiffer material or allow more",
            figures(found.displacement),
            figures(limit)
        ),
        (true, true) => format!(
            "the densest print allowed does not carry the loads: its lowest safety factor is {} of the {} wanted; allow more wall loops or a higher infill, take a stronger material or lower the factor",
            figures(found.lowest()),
            figures(wanted.safety_factor)
        ),
        (true, false) => format!(
            "the densest print allowed moves too far under the loads: {}\u{a0}mm of the {}\u{a0}mm allowed; allow more wall loops or a higher infill, take a stiffer material or allow more",
            figures(found.displacement),
            figures(limit)
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WANTED: Wanted = Wanted {
        safety_factor: 2.0,
        max_displacement: Some(0.5),
    };

    fn found(amount: f64, factor: f64, displacement: f64) -> Found {
        Found {
            amount,
            factor,
            layer_factor: None,
            kept_factor: None,
            displacement,
        }
    }

    fn round(found: Result<Found, String>) -> Round {
        Round {
            iterations: 10,
            settled: true,
            share: 0.3,
            found,
        }
    }

    #[test]
    fn the_worse_of_the_factor_and_the_displacement_decides() {
        assert_eq!(WANTED.margin(&found(1.0, 3.0, 0.25)), 1.5);
        assert_eq!(WANTED.margin(&found(1.0, 3.0, 1.0)), 0.5);
        assert!(WANTED.held_by(&found(1.0, 2.0, 0.5)));
        assert!(!WANTED.held_by(&found(1.0, 1.99, 0.1)));
        let mut print = found(1.0, 3.0, 0.1);
        print.layer_factor = Some(1.0);
        assert_eq!(WANTED.margin(&print), 0.5);
        assert!(
            Wanted {
                safety_factor: 0.0,
                ..WANTED
            }
            .check()
            .is_err()
        );
        assert!(
            Wanted {
                max_displacement: Some(0.0),
                ..WANTED
            }
            .check()
            .is_err()
        );
    }

    #[test]
    fn the_lightest_that_held_is_kept_and_else_the_nearest() {
        let rounds = [
            round(Ok(found(10.0, 2.6, 0.1))),
            round(Ok(found(7.0, 1.9, 0.1))),
            round(Ok(found(8.0, 2.2, 0.1))),
            round(Err("it fell apart".to_owned())),
        ];
        assert_eq!(Lightest::best(&WANTED, &rounds), Some(2));
        assert_eq!(Lightest::best(&WANTED, &rounds[1..2]), Some(0));
        let weak = [
            round(Ok(found(7.0, 1.2, 0.1))),
            round(Ok(found(9.0, 1.8, 0.1))),
        ];
        assert_eq!(Lightest::best(&WANTED, &weak), Some(1));
        assert_eq!(Lightest::best(&WANTED, &rounds[3..]), Some(0));
        assert_eq!(Lightest::best(&WANTED, &[]), None);
    }

    /// A body whose stress is always 1.25 times the voxels': the first
    /// round's limits come out right at once, tightened by the ratio.
    #[test]
    fn the_limits_are_tightened_and_loosened_by_the_ratio() {
        let mut steering = Steering::default();
        steering.learn([1.0, 0.0], Some([1.25, 0.0]), false);
        let [stress, displacement] = steering.limits();
        assert!((stress * 1.25 - 1.0 / AIM).abs() < 1e-12, "{stress}");
        assert_eq!(displacement, 1.0);
        let mut steering = Steering::default();
        steering.learn([1.0, 0.0], Some([0.8, 0.0]), false);
        assert!((steering.limits()[0] * 0.8 - 1.0 / AIM).abs() < 1e-12);
        // Not more than twice in a round.
        let mut steering = Steering::default();
        assert!((steering.learn([1.0, 0.0], Some([5.0, 0.0]), false) - 2.0).abs() < 1e-12);
        assert!((steering.limits()[0] - 0.5).abs() < 1e-12);
    }

    /// With a design on either side the next limits lie between the two,
    /// whatever the ratio of the last one says.
    #[test]
    fn between_two_designs_the_limits_lie_between_theirs() {
        let mut steering = Steering::default();
        steering.learn([1.0, 0.0], Some([0.8, 0.0]), false);
        steering.learn([1.22, 0.0], Some([1.3, 0.0]), false);
        let next = steering.limits()[0];
        assert!(next > 1.0 && next < 1.22, "{next}");
        // By the logarithms: where the line between them passes the aim.
        let share = ((1.0 / AIM).ln() - 0.8f64.ln()) / (1.3f64.ln() - 0.8f64.ln());
        assert!((next.ln() - share * 1.22f64.ln()).abs() < 1e-12);
        // Nothing held and one round left: the aim is a little higher.
        let mut last = Steering::default();
        last.learn([1.0, 0.0], Some([1.1, 0.0]), true);
        assert!((last.limits()[0] * 1.1 - 1.0 / LAST_AIM).abs() < 1e-12);
        // A body that could not be analysed: tighter.
        let mut broken = Steering::default();
        broken.learn([1.0, 0.0], None, false);
        assert_eq!(broken.limits()[0], AFTER_A_BROKEN_ONE);
    }

    /// The design a search starts from gives the first limits and no side to
    /// look between; one fitted place by place follows its last round only.
    #[test]
    fn the_start_and_a_fitted_design_are_no_side_to_look_between() {
        let mut steering = Steering::default();
        steering.start([1.8, 0.0], [0.98, 0.0]);
        let first = steering.limits()[0];
        assert!((first - 1.8 / (0.98 * AIM)).abs() < 1e-12, "{first}");
        // Much weaker than its voxels said: by the ratio, not towards the
        // start, which held with the same limit.
        steering.learn([first, 0.0], Some([1.5, 0.0]), false);
        let second = steering.limits()[0];
        assert!((second - first / (1.5 * AIM)).abs() < 1e-12, "{second}");
        let mut steering = Steering::fitted();
        steering.learn([0.9, 0.5], Some([0.9, 0.4]), false);
        steering.learn([1.1, 0.7], Some([1.1, 0.6]), false);
        let [strength, displacement] = steering.limits();
        assert!((strength - 1.0 / AIM).abs() < 1e-12, "{strength}");
        // The displacement's are the same measure in every round.
        assert!((displacement - 0.7 / (0.6 * AIM)).abs() < 1e-12);
    }

    /// Bodies whose factor grows with the thickness as `has` says, their
    /// amount with it: the thicknesses analysed and what was kept.
    fn brought(has: &dyn Fn(f64) -> Result<f64, String>) -> (Vec<f64>, Checked<f64>) {
        let mut seen = Vec::new();
        let thickness = Thickness {
            start: 0.5,
            range: [0.2, 0.8],
            slope: 1.0,
            enough: on_the_limits(),
            apart: f64::NEG_INFINITY,
        };
        let checked = onto_the_limits(&WANTED, thickness, None, &mut |at| {
            seen.push(at);
            Ok((at, has(at).map(|factor| found(100.0 * at, factor, 0.1))))
        })
        .unwrap();
        (seen, checked)
    }

    #[test]
    fn a_design_is_brought_onto_its_limits() {
        // Right from the start: analysed once.
        let (seen, checked) = brought(&|_| Ok(2.04));
        assert_eq!((seen.len(), checked.design), (1, 0.5));
        // Too weak and too strong, with other slopes than the one taken.
        for (own, slope) in [(1.6, 2.0), (1.7, 0.7), (2.9, 1.5), (2.4, 0.6)] {
            let of = |at: f64| own * f64::exp(slope * (at - 0.5));
            let (seen, checked) = brought(&|at| Ok(of(at)));
            let factor = checked.found.as_ref().unwrap().factor;
            assert!(
                seen.len() <= ANALYSES && (2.0..=2.1).contains(&factor),
                "{own}, {slope}: {seen:?}, {factor}"
            );
            assert_eq!(factor, of(checked.design));
            // The rounds are steered by the design as it was optimised.
            assert!((checked.own.unwrap()[0] - 2.0 / own).abs() < 1e-12);
        }
        // Thin members that close: too weak by far at the start, then far
        // stronger than it need be.
        let (seen, checked) = brought(&|at| {
            Ok(if at < 0.58 {
                0.4
            } else {
                1.2 + 3.4 * (1.0 - f64::exp(-12.0 * (at - 0.58)))
            })
        });
        let factor = checked.found.as_ref().unwrap().factor;
        assert!((2.0..2.6).contains(&factor), "{seen:?}, {factor}");
        // Fallen apart: thicker.
        let (seen, checked) = brought(&|at| {
            if at < 0.6 {
                Err("it fell apart".to_owned())
            } else {
                Ok(2.05)
            }
        });
        assert!(seen.len() > 1 && checked.own.is_none());
        assert!(checked.found.is_ok(), "{seen:?}");
        // Fallen apart is not enough however little is asked for, and a body
        // that is left with next to nothing is not made as much thicker.
        for (broken, next) in [
            (Err("it fell apart".to_owned()), None),
            (Ok(found(50.0, 0.11, 0.1)), None),
            (Ok(found(50.0, 0.7, 0.1)), Some(0.5)),
        ] {
            let mut seen = Vec::new();
            let checked = onto_the_limits(
                &WANTED,
                Thickness {
                    start: 0.5,
                    range: [0.2, 0.9],
                    slope: 1.0,
                    enough: [-1.2, 0.2],
                    apart: -1.2,
                },
                None,
                &mut |at| {
                    seen.push(at);
                    let found = if at < 0.6 {
                        broken.clone()
                    } else {
                        Ok(found(100.0 * at, 1.5, 0.1))
                    };
                    Ok((at, found))
                },
            )
            .unwrap();
            let thicker = 0.5 + AIM.ln() - AFTER_A_BROKEN_ONE.ln();
            assert!(
                (seen[seen.len() - 1] - next.unwrap_or(thicker)).abs() < 1e-12,
                "{seen:?}"
            );
            assert!(checked.found.is_ok(), "{seen:?}");
        }
        // What is known of the first is not analysed again.
        let mut seen = Vec::new();
        let checked = onto_the_limits(
            &WANTED,
            Thickness {
                start: 0.5,
                range: [0.2, 0.8],
                slope: 1.0,
                enough: on_the_limits(),
                apart: f64::NEG_INFINITY,
            },
            Some((0.5, Ok(found(50.0, 1.8, 0.1)))),
            &mut |at| {
                seen.push(at);
                Ok((at, Ok(found(100.0 * at, 3.6 * at, 0.1))))
            },
        )
        .unwrap();
        assert!(!seen.is_empty() && !seen.contains(&0.5), "{seen:?}");
        let factor = checked.found.as_ref().unwrap().factor;
        assert!((2.0..=2.1).contains(&factor), "{seen:?}, {factor}");
        assert!((checked.own.unwrap()[0] - 2.0 / 1.8).abs() < 1e-12);
        // One unlucky mesh on the way does not send the next design far off.
        let (seen, checked) = brought(&|at| {
            Ok(if (0.52..0.53).contains(&at) {
                1.6
            } else {
                1.99 + (at - 0.5)
            })
        });
        assert!((0.52..0.53).contains(&seen[1]), "{seen:?}");
        assert!(seen.iter().all(|at| *at < 0.62), "{seen:?}");
        let factor = checked.found.as_ref().unwrap().factor;
        assert!((2.0..=2.1).contains(&factor), "{seen:?}, {factor}");
        // Never strong enough: the nearest, and no end without a new design.
        let (seen, checked) = brought(&|at| Ok(1.0 + 0.1 * at));
        assert!(seen.len() <= ANALYSES);
        assert_eq!(checked.design, 0.8);
        // Among those that hold the lightest is kept.
        let (_, checked) = brought(&|at| Ok(if at > 0.45 { 3.0 } else { 1.0 }));
        assert!(checked.design > 0.45 && checked.design <= 0.5);
    }

    #[test]
    fn steps_shorten_where_a_limit_is_passed() {
        let mut pace = Pace::new(0.2);
        assert_eq!(pace.after(0.9), 0.2);
        assert!((pace.after(1.5) - 0.12).abs() < 1e-12);
        for _ in 0..20 {
            pace.after(1.5);
        }
        assert!((pace.after(1.5) - 0.02).abs() < 1e-12);
        assert!((pace.after(1.0) - 0.023).abs() < 1e-12);
    }

    #[test]
    fn the_displacement_measures_loads_are_its_derivatives() {
        // Three nodes, the second not loaded.
        let forces = vec![vec![0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0]];
        let u = vec![vec![0.1, -0.4, 0.2, 9.0, 9.0, 9.0, 0.3, 0.1, -0.2]];
        let measured = displacement(&forces, &u);
        assert!((measured.max - 0.21f64.sqrt()).abs() < 1e-12);
        assert!(measured.norm >= measured.max);
        for i in 0..9 {
            let step = 1e-6;
            let at = |by: f64| {
                let mut v = u.clone();
                v[0][i] += by;
                displacement(&forces, &v).norm
            };
            let numeric = (at(step) - at(-step)) / (2.0 * step);
            assert!((numeric - measured.loads[0][i]).abs() < 1e-7, "{i}");
        }
    }

    #[test]
    fn a_result_is_called_what_it_is() {
        let ended = |factor: f64, moved: f64, end: LightestEnd| Lightest {
            wanted: WANTED,
            rounds: vec![round(Ok(found(1.0, factor, moved)))],
            chosen: Some(0),
            end,
            buckling: Vec::new(),
        };
        // 1.999 is not 2: it is not rounded up to what is wanted.
        let text = ended(1.999, 0.1, LightestEnd::NotHeld).message(false);
        assert!(
            text.starts_with(
                "the shape does not hold: its lowest safety factor is 1.99 of the 2 wanted"
            ),
            "{text}"
        );
        let text = ended(9.0, 0.6, LightestEnd::Stopped).message(true);
        assert!(
            text.starts_with("the print does not hold: its loaded faces move more than allowed"),
            "{text}"
        );
        let text = ended(2.04, 0.1, LightestEnd::Found).message(false);
        assert_eq!(
            text,
            "the shape holds: its lowest safety factor is 2.04, wanted is 2"
        );
        // Stopped: it holds, but is not called the lightest.
        let text = ended(2.04, 0.1, LightestEnd::Stopped).message(false);
        assert!(text.starts_with("stopped: this shape holds, but"), "{text}");
        let text = ended(2.4, 0.1, LightestEnd::Rounds).message(true);
        assert!(text.contains("more to spare than wanted"), "{text}");
        let text = ended(5.0, 0.1, LightestEnd::Least).message(true);
        assert!(
            text.contains("the print settings and not the loads decide"),
            "{text}"
        );
        let mut unchecked = ended(2.0, 0.1, LightestEnd::Stopped);
        unchecked.rounds = vec![round(Err("stopped before it was checked".to_owned()))];
        assert_eq!(
            unchecked.message(false),
            "the shape is not known to hold: stopped before it was checked"
        );
        assert!(!unchecked.holds());
    }

    #[test]
    fn buckling_is_told_of_below_the_wanted_factor_only() {
        let case = |multiplier: Option<f64>, why: Option<&str>| Buckling {
            load_case: "Push".to_owned(),
            multiplier,
            place: None,
            why: why.map(str::to_owned),
        };
        let text = case(Some(1.3), None).message(2.0).expect("told");
        assert!(
            text.starts_with("a thin member can buckle in Push at 1.3 times the loads"),
            "{text}"
        );
        assert_eq!(case(Some(2.1), None).message(2.0), None);
        assert_eq!(case(None, None).message(2.0), None);
        assert!(case(None, Some("too large")).message(2.0).is_some());
    }

    #[test]
    fn what_cannot_hold_is_said_with_what_it_reaches() {
        let text = too_weak(&WANTED, &found(1.0, 1.234, 0.1), false).to_string();
        assert!(
            text.contains("its lowest safety factor is 1.23 of the 2 wanted"),
            "{text}"
        );
        assert!(text.contains("make the design space larger"), "{text}");
        let text = too_weak(&WANTED, &found(1.0, 9.0, 12.0), true).to_string();
        assert!(
            text.contains("12\u{a0}mm of the 0.5\u{a0}mm allowed"),
            "{text}"
        );
        assert_eq!(figures(123.4), "123");
        assert_eq!(figures(0.012345), "0.0123");
        assert_eq!(figures(20.0), "20");
    }
}
