// SPDX-License-Identifier: MIT
//! What a node's move and a flip are for (mitcad#5950).
//!
//! The mesh is compared by its worst element and by its mean radius ratio
//! (mitcad#1335 section 15), and the two ask for different things. Near the
//! body's worst element a move or a flip is for the worst element round it.
//! Above a floor over it ([`mean_floor`]) nothing there counts but the mean,
//! so the move or the flip is for the mean alone, and may lower the worst
//! element round it down to the floor. The nodes' moves and every flip and
//! removal share the floor, so that one does not undo the other's work:
//! above it the mean only rises, below it the worst never gets worse.
//!
//! The comparison also counts the smallest and the largest dihedral angle
//! and the share of elements under a radius ratio of 0.3 (mitcad#5949). A
//! change that made one of these worse took a body from one side of the
//! comparison to the other, so a move, a flip or a split keeps them all
//! ([`Floors`]): no angle beyond the body's worst ones, no more poor elements
//! at a place than there were. It is not held to more than that. Kept from
//! any worse angle in a band above the body's worst, well-shaped bodies had
//! nearly every move refused: a box's mean radius ratio fell from 0.849 to
//! 0.811 and its worst from 0.570 to 0.437. Raising the angles themselves is
//! a pass of its own ([`super::boundary::lift`]).

use super::SPLIT_BELOW;

/// A flip is made for the worst when it raises the smallest radius ratio of
/// the elements it replaces by more than this.
pub(super) const FLIP_GAIN: f64 = 1e-4;

/// A flip is made for the mean when it raises the sum of the elements'
/// radius ratios, each less the mesh's mean, by more than this.
const MEAN_GAIN: f64 = 1e-3;

/// Elements at least this good are far above the 0.3 whose share the
/// comparison counts: above it a move or a flip may be for the mean.
pub(super) const MEAN_FLOOR: f64 = 0.5;

/// An element within this of the body's worst counts with it: the elements
/// just above the worst still rise with it.
pub(super) const WORST_BAND: f64 = 0.05;

/// The sine of 30° over a regular tetrahedron's dihedral angle's: a mesh with
/// no smaller angle is clear of every reference mesh of the comparison, whose
/// best, a box's, has 28.98°.
pub(super) const CLEAR_SHARP: f64 = 0.530_330_085_889_910_6;

/// The same for 130°, the largest angle: the reference's best is 134.3°.
pub(super) const CLEAR_BLUNT: f64 = 0.812_512_830_629_552_7;

/// A mesh with at most this share of poor elements is clear of the reference
/// mesh of every body of the comparison that still has any after the
/// improvement: of their references the best has 0.0081 %, one with none
/// has none here either.
const CLEAR_POOR: f64 = 5e-5;

/// The comparison's rounding (`compare_with_reference` of the model).
const ROUNDING: f64 = 1e-9;

/// An element's shape by the measures the comparison takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Form {
    /// Its radius ratio.
    pub(crate) ratio: f64,
    /// The sine of its smallest dihedral angle over a regular
    /// tetrahedron's: 0.43 for 23.8°; a right angle's without an acute one.
    pub(crate) sharp: f64,
    /// The sine of its largest dihedral angle over a regular tetrahedron's:
    /// 0.43 for 156.2°; a right angle's without an obtuse one.
    pub(crate) blunt: f64,
}

impl Form {
    /// No element: every one is lower.
    pub(super) const NONE: Self = Self {
        ratio: f64::INFINITY,
        sharp: f64::INFINITY,
        blunt: f64::INFINITY,
    };

    /// The lower of each measure.
    pub(super) fn lower(self, other: Self) -> Self {
        Self {
            ratio: self.ratio.min(other.ratio),
            sharp: self.sharp.min(other.sharp),
            blunt: self.blunt.min(other.blunt),
        }
    }

    /// The smallest sine of its dihedral angles over a regular one's.
    pub(crate) fn sine(self) -> f64 {
        self.sharp.min(self.blunt)
    }

    /// The lowest of the measures.
    pub(crate) fn least(self) -> f64 {
        self.ratio.min(self.sine())
    }

    /// How far its worse angle is from the clear ones ([`CLEAR_SHARP`],
    /// [`CLEAR_BLUNT`]): 1 and more when both are clear.
    pub(super) fn clearance(self) -> f64 {
        (self.sharp / CLEAR_SHARP).min(self.blunt / CLEAR_BLUNT)
    }
}

/// The elements at a place, or a whole mesh's, by the comparison's measures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    /// The lowest of each measure.
    pub(super) low: Form,
    /// How many have a radius ratio under [`SPLIT_BELOW`].
    pub(super) poor: usize,
    pub(super) count: usize,
    /// The sum of their radius ratios.
    pub(super) sum: f64,
}

impl Place {
    pub(super) fn of(forms: impl IntoIterator<Item = Form>) -> Self {
        let mut place = Self {
            low: Form::NONE,
            poor: 0,
            count: 0,
            sum: 0.0,
        };
        for form in forms {
            place.add(form);
        }
        place
    }

    pub(super) fn add(&mut self, form: Form) {
        self.low = self.low.lower(form);
        self.poor += usize::from(form.ratio < SPLIT_BELOW);
        self.count += 1;
        self.sum += form.ratio;
    }

    /// The mean radius ratio.
    pub(super) fn mean(&self) -> f64 {
        self.sum / self.count.max(1) as f64
    }

    /// The radius ratios, each less `mean`: what these elements add to a
    /// mesh's mean of that.
    pub(super) fn gain(&self, mean: f64) -> f64 {
        self.sum - self.count as f64 * mean
    }

    /// Whether a mesh of these measures is no worse than one of `before`:
    /// the worst radius ratio, the angles where they are not clear of the
    /// reference's, the mean and the poor elements. Their number, not their
    /// share: a flip that lowers the count of elements round others is no
    /// loss. Up to [`CLEAR_POOR`] they may be more: a better worst element
    /// often takes its neighbours just below 0.3, and a pass that did that
    /// was undone in bodies with a hundredth of the reference's poor ones.
    pub(super) fn no_worse_than(&self, before: &Self) -> bool {
        self.low.ratio >= before.low.ratio - ROUNDING
            && self.low.sharp >= before.low.sharp.min(CLEAR_SHARP) - ROUNDING
            && self.low.blunt >= before.low.blunt.min(CLEAR_BLUNT) - ROUNDING
            && (self.poor <= before.poor || self.poor as f64 <= CLEAR_POOR * self.count as f64)
            && self.mean() >= before.mean() - ROUNDING
    }
}

/// What a pass gives up at a place for something else there. The whole
/// mesh's measures are compared after each pass, whichever it was
/// ([`super::kept`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Care {
    /// A little of the mean, for a place's worst element.
    #[default]
    Usual,
    /// Nothing: the mean radius ratio does not fall at any place either.
    Mean,
    /// More poor elements for a better worst one, at the body's worst
    /// elements only.
    Worst,
}

/// What an operation keeps the elements above, in a body whose measures are
/// known: below a floor no element gets worse by its measure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Floors {
    /// [`mean_floor`].
    pub(super) ratio: f64,
    /// The body's worst angles ([`Form::sharp`], [`Form::blunt`]), or the
    /// clear ones where its own are better.
    pub(super) sharp: f64,
    pub(super) blunt: f64,
    /// Places whose worst radius ratio is at least this get no more poor
    /// elements.
    poor_from: f64,
    /// The mesh's mean, when no place may lower it.
    mean: Option<f64>,
}

impl Floors {
    /// For a body whose elements are `body`.
    pub(super) fn of(body: &Place, care: Care) -> Self {
        let finite = |x: f64| if x.is_finite() { x.max(0.0) } else { 0.0 };
        let worst = finite(body.low.ratio);
        Self {
            ratio: mean_floor(worst),
            sharp: finite(body.low.sharp).min(CLEAR_SHARP),
            blunt: finite(body.low.blunt).min(CLEAR_BLUNT),
            poor_from: if care == Care::Worst {
                worst + WORST_BAND
            } else {
                0.0
            },
            mean: (care == Care::Mean).then(|| body.mean()),
        }
    }

    /// None: for the steps on the way to a place that is held to its floors
    /// at the end ([`super::tips`]).
    pub(super) fn none() -> Self {
        Self {
            ratio: 0.0,
            sharp: 0.0,
            blunt: 0.0,
            poor_from: f64::INFINITY,
            mean: None,
        }
    }

    /// The same for a pass that raises the angles: one that is not clear of
    /// the reference's gets worse nowhere.
    pub(super) fn for_angles(self) -> Self {
        Self {
            sharp: CLEAR_SHARP,
            blunt: CLEAR_BLUNT,
            ..self
        }
    }

    /// Whether the elements at a place may go from `now` to `new` by their
    /// angles, the poor ones among them and, with [`Care::Mean`], the mean.
    pub(super) fn keeps(&self, new: &Place, now: &Place) -> bool {
        new.low.sharp >= now.low.sharp.min(self.sharp)
            && new.low.blunt >= now.low.blunt.min(self.blunt)
            && (new.poor <= now.poor || now.low.ratio < self.poor_from)
            && self
                .mean
                .is_none_or(|mean| new.gain(mean) >= now.gain(mean))
    }

    /// [`Floors::keeps`], and the worst radius ratio no lower, or only above
    /// its floor.
    pub(super) fn allows(&self, new: &Place, now: &Place) -> bool {
        new.low.ratio >= now.low.ratio.min(self.ratio) && self.keeps(new, now)
    }

    /// Whether what `tried` did not allow is not allowed by these either:
    /// the same goals and no lower floor of the angles.
    pub(super) fn covers(&self, tried: &Self) -> bool {
        self.ratio == tried.ratio
            && self.sharp >= tried.sharp
            && self.blunt >= tried.blunt
            && self.poor_from == tried.poor_from
            && self.mean == tried.mean
    }
}

/// The radius ratio above which only the mean counts, in a body whose worst
/// element's is `body_worst`.
fn mean_floor(body_worst: f64) -> f64 {
    MEAN_FLOOR.max(body_worst + WORST_BAND)
}

/// The radius ratios of a node's elements.
#[derive(Clone, Copy, Debug)]
pub(super) struct StarQuality {
    /// The sum of their inverses.
    pub(super) inverse: f64,
    /// All the measures.
    pub(super) place: Place,
}

/// What a node's move, or the choice among the ways to replace a set of
/// elements, is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Goal {
    /// The worst element. A node moves to lower the sum of its elements'
    /// inverse radius ratios (a smooth measure the worst dominates), its
    /// worst no lower.
    Worst,
    /// The mesh's mean radius ratio: the sum of the elements' radius ratios
    /// raised, none below `floor`.
    Mean { floor: f64 },
}

impl Goal {
    /// The goal of a node whose worst element's radius ratio is `worst`, in
    /// a body whose floor ([`Floors`]) is `floor`. By the sum of the inverses
    /// alone, a node far above the body's worst still trades the mean for its
    /// own worst element, which the comparison does not count there.
    pub(super) fn of(worst: f64, floor: f64) -> Self {
        if worst >= floor {
            Goal::Mean { floor }
        } else {
            Goal::Worst
        }
    }

    /// The measure a node's move lowers.
    pub(super) fn objective(self, quality: &StarQuality) -> f64 {
        match self {
            Goal::Worst => quality.inverse,
            Goal::Mean { .. } => -quality.place.sum,
        }
    }

    /// Whether a node's step that leaves its worst element at `worst` may be
    /// taken, `now` its worst before the step. With the worst as the goal, a
    /// worst of `good` or more need not be kept.
    pub(super) fn allows(self, worst: f64, now: f64, good: f64) -> bool {
        match self {
            Goal::Worst => worst >= now.min(good),
            Goal::Mean { floor } => worst >= floor,
        }
    }

    /// The value of the elements of radius ratios `ratios` together, larger
    /// for better: the smallest, or the sum; minus infinity when one is not
    /// allowed (flat, turned over or below the floor).
    pub(super) fn value(self, ratios: &[f64]) -> f64 {
        let low = ratios.iter().copied().fold(f64::INFINITY, f64::min);
        match self {
            _ if ratios.iter().any(|r| r.is_nan() || *r <= 0.0) => f64::NEG_INFINITY,
            Goal::Worst => low,
            Goal::Mean { floor } if low < floor => f64::NEG_INFINITY,
            Goal::Mean { .. } => ratios.iter().sum(),
        }
    }

    /// The value of two sets of elements together.
    pub(super) fn join(self, a: f64, b: f64) -> f64 {
        match self {
            Goal::Worst => a.min(b),
            Goal::Mean { .. } => a + b,
        }
    }

    /// The value of no elements.
    pub(super) fn nothing(self) -> f64 {
        match self {
            Goal::Worst => f64::INFINITY,
            Goal::Mean { .. } => 0.0,
        }
    }
}

/// Judges a pass's flips: the mesh's mean radius ratio and the floor above
/// which only it counts, both as the pass begins.
#[derive(Clone, Copy, Debug)]
pub(super) struct Judge {
    /// The mesh's mean radius ratio.
    pub(super) mean: f64,
    pub(super) floors: Floors,
}

impl Judge {
    /// For the mesh whose elements' shapes are `forms`.
    pub(super) fn new(forms: &[Form], care: Care) -> Self {
        let body = Place::of(forms.iter().copied());
        Self {
            mean: body.mean(),
            floors: Floors::of(&body, care),
        }
    }

    /// The goals to choose new elements by, in the order they are tried,
    /// for elements whose smallest radius ratio is `low`: below the floor
    /// the worst, then the mean with the worst kept; above it the mean.
    pub(super) fn goals(&self, low: f64) -> Vec<Goal> {
        if low < self.floors.ratio {
            vec![Goal::Worst, Goal::Mean { floor: low }]
        } else {
            vec![Goal::Mean {
                floor: self.floors.ratio,
            }]
        }
    }

    /// The elements' radius ratios, each less the mesh's mean: three
    /// elements in place of two raise the mean only when the third is better
    /// than it, two in place of three only when the one fewer was below it.
    pub(super) fn gain(&self, forms: &[Form]) -> f64 {
        forms.iter().map(|f| f.ratio - self.mean).sum()
    }

    /// Whether elements of shapes `new` are better than those of `old`,
    /// which they replace, by their radius ratios; never where
    /// [`Floors::keeps`] refuses them. Where the smallest of `old` is below
    /// the floor: the smallest raised by more than [`FLIP_GAIN`], or no lower
    /// and the mesh's mean raised. Above the floor: the mean raised by more
    /// than [`MEAN_GAIN`], none of `new` below the floor. There a flip that
    /// raises the smallest and lowers the mean is not made: it would give
    /// away what is measured for what is not, and the next pass would turn
    /// it back for the mean.
    pub(super) fn better(&self, old: &[Form], new: &[Form]) -> bool {
        if old.is_empty() || new.is_empty() {
            return false;
        }
        let place = |forms: &[Form]| Place::of(forms.iter().copied());
        let (now, then) = (place(old), place(new));
        if !self.floors.keeps(&then, &now) {
            return false;
        }
        let floor = self.floors.ratio;
        if now.low.ratio < floor && then.low.ratio > now.low.ratio + FLIP_GAIN {
            return true;
        }
        then.low.ratio >= now.low.ratio.min(floor)
            && then.gain(self.mean) > now.gain(self.mean) + MEAN_GAIN
    }
}

#[cfg(test)]
mod tests {
    use super::{CLEAR_BLUNT, CLEAR_SHARP, Care, Floors, Form, Goal, Judge, MEAN_FLOOR, Place};

    fn form(ratio: f64, sharp: f64, blunt: f64) -> Form {
        Form {
            ratio,
            sharp,
            blunt,
        }
    }

    fn judge_of(forms: &[Form]) -> Judge {
        Judge::new(forms, Care::Usual)
    }

    /// Elements of these radius ratios with a regular tetrahedron's angles.
    fn even<const N: usize>(ratios: [f64; N]) -> [Form; N] {
        ratios.map(|ratio| form(ratio, 1.0, 1.0))
    }

    /// A node moves for the mean only when its worst element is above both
    /// the floor and the body's worst by the band; its elements then stay
    /// above both.
    #[test]
    fn a_node_far_above_the_worst_moves_for_the_mean() {
        let floor = |worst: f64| judge_of(&even([worst])).floors.ratio;
        assert_eq!(Goal::of(0.3, floor(0.1)), Goal::Worst);
        assert_eq!(Goal::of(0.52, floor(0.5)), Goal::Worst);
        let mean = Goal::of(0.7, floor(0.2));
        assert_eq!(mean, Goal::Mean { floor: MEAN_FLOOR });
        let above_the_worst = Goal::Mean { floor: 0.55 };
        assert_eq!(Goal::of(0.7, floor(0.5)), above_the_worst);
        assert!(mean.allows(0.55, 0.7, 0.9) && !mean.allows(0.49, 0.7, 0.9));
        assert!(!Goal::Worst.allows(0.55, 0.7, 0.9));
    }

    /// Below the floor a flip that raises the smallest radius ratio is made
    /// whatever the mean; above it only one that raises the mesh's mean, an
    /// element more or fewer counted against that mean.
    #[test]
    fn a_flip_is_for_the_worst_below_the_floor_and_for_the_mean_above_it() {
        // A mesh of mean 0.8 and worst 0.2: the floor is 0.5.
        let judge = judge_of(&even([0.2, 1.0, 1.0, 1.0]));
        assert!((judge.mean - 0.8).abs() < 1e-12);
        // The smallest raised from below the floor, the mean lowered.
        assert!(judge.better(&even([0.4, 0.95, 0.95]), &even([0.5, 0.5])));
        // Above the floor the same trade is not made.
        assert!(!judge.better(&even([0.6, 0.95, 0.95]), &even([0.65, 0.65])));
        // The smallest lowered but above the floor, the mean raised.
        assert!(judge.better(&even([0.6, 0.7]), &even([0.58, 0.95, 0.9])));
        // The same below the floor.
        assert!(!judge.better(&even([0.45, 0.7]), &even([0.44, 0.95, 0.9])));
        // Three elements of 0.75 for two of 0.76: their sum is larger, but
        // each is below the mesh's mean, so the mean falls; in a mesh whose
        // mean is lower than they are, it rises.
        assert!(!judge.better(&even([0.76, 0.76]), &even([0.75, 0.75, 0.75])));
        let poorer = judge_of(&even([0.2, 0.8, 0.8]));
        assert!(poorer.better(&even([0.76, 0.76]), &even([0.75, 0.75, 0.75])));
        // Nothing gained, nothing made.
        assert!(!judge.better(&even([0.7, 0.8]), &even([0.7, 0.8])));
        assert!(!judge.better(&even([]), &even([0.9])));
    }

    /// No flip for the mean takes an element below the body's worst and the
    /// band over it: in a mesh whose worst is 0.52 the floor is 0.57.
    #[test]
    fn a_flip_for_the_mean_keeps_clear_of_the_body_worst() {
        let judge = judge_of(&even([0.52, 0.9, 0.9]));
        assert!(!judge.better(&even([0.6, 0.7]), &even([0.55, 0.95, 0.95])));
        assert!(judge.better(&even([0.6, 0.7]), &even([0.58, 0.95, 0.95])));
    }

    /// The clear angles are 30° and 130°, over a regular tetrahedron's.
    #[test]
    fn the_clear_angles_are_30_and_130_degrees() {
        let regular = 8f64.sqrt() / 3.0;
        assert!((CLEAR_SHARP * regular - 0.5).abs() < 1e-12);
        assert!((CLEAR_BLUNT * regular - 130f64.to_radians().sin()).abs() < 1e-12);
    }

    /// A box's mesh (mitcad#5949): its smallest angle 36.4° (0.629 of a
    /// regular tetrahedron's sine), its largest 133.4° (0.771), its worst
    /// radius ratio 0.437, its mean 0.811. A flip for the mean may leave an
    /// angle of 30.5° (0.538), which no reference mesh reaches, though the
    /// place had 40° (0.682): kept to the place's own angles, that mean was
    /// never raised. It may not leave one of 23.8° (0.428), nor one of 140°
    /// (0.682), larger than the body's largest.
    #[test]
    fn a_flip_keeps_the_bodys_worst_angles_and_not_each_places() {
        let judge = judge_of(&[form(0.437, 0.629, 0.771), form(0.9, 0.9, 1.0)]);
        assert_eq!(judge.floors.sharp, CLEAR_SHARP);
        assert_eq!(judge.floors.blunt, 0.771);
        let old = [form(0.6, 0.682, 0.9), form(0.7, 0.8, 0.9)];
        let new = |sharp: f64, blunt: f64| [form(0.58, sharp, blunt), form(0.9, 0.9, 1.0)];
        assert!(judge.better(&old, &new(0.538, 0.9)));
        assert!(!judge.better(&old, &new(0.428, 0.9)));
        assert!(judge.better(&old, &new(0.6, 0.78)));
        assert!(!judge.better(&old, &new(0.6, 0.682)));
        // Where the place has the body's worst angle already, no worse one.
        let worst = [form(0.6, 0.4, 0.9), form(0.7, 0.8, 0.9)];
        assert!(judge.better(&worst, &new(0.4, 0.9)));
        assert!(!judge.better(&worst, &new(0.39, 0.9)));
    }

    /// One element of 0.1 for two of 0.2: the worst is better, but the mesh
    /// has a poor element more, so the flip is made only in the pass that
    /// tries the body's worst elements that way, and there only at them.
    #[test]
    fn a_place_gets_no_more_poor_elements() {
        let forms = even([0.1, 0.25, 0.9, 0.9]);
        let usual = judge_of(&forms);
        assert!(!usual.better(&even([0.1, 0.5, 0.5]), &even([0.2, 0.2])));
        assert!(usual.better(&even([0.1, 0.5, 0.5]), &even([0.2, 0.4])));
        let trial = Judge::new(&forms, Care::Worst);
        assert!(trial.better(&even([0.1, 0.5, 0.5]), &even([0.2, 0.2])));
        assert!(!trial.better(&even([0.2, 0.5, 0.5]), &even([0.25, 0.25])));
    }

    /// With [`Care::Mean`] a flip that raises a place's worst and lowers the
    /// mesh's mean is not made.
    #[test]
    fn a_careful_flip_never_lowers_the_mean() {
        let forms = even([0.2, 1.0, 1.0, 1.0]);
        let (old, new) = (even([0.4, 0.95, 0.95]), even([0.5, 0.5]));
        assert!(judge_of(&forms).better(&old, &new));
        let careful = Judge::new(&forms, Care::Mean);
        assert!(!careful.better(&old, &new));
        assert!(careful.better(&old, &even([0.5, 0.95, 0.95])));
    }

    /// The box again: 0.570 and 0.849 with 23.8° is worse than 0.437 and
    /// 0.811 with 36.4°, by its smallest angle; with 30.5° it is better,
    /// though that angle too is smaller, as 30° is clear of the reference.
    #[test]
    fn a_mesh_is_compared_by_every_measure() {
        let mesh = |low: Form, poor: usize, mean: f64| Place {
            low,
            poor,
            count: 4_295,
            sum: 4_295.0 * mean,
        };
        let before = mesh(form(0.437, 0.629, 0.771), 0, 0.811);
        assert!(before.no_worse_than(&before));
        assert!(!mesh(form(0.570, 0.428, 0.9), 0, 0.849).no_worse_than(&before));
        assert!(mesh(form(0.570, 0.538, 0.9), 0, 0.849).no_worse_than(&before));
        assert!(!mesh(form(0.570, 0.538, 0.7), 0, 0.849).no_worse_than(&before));
        assert!(!mesh(form(0.436, 0.629, 0.9), 0, 0.849).no_worse_than(&before));
        assert!(!mesh(form(0.570, 0.629, 0.9), 0, 0.810).no_worse_than(&before));
        assert!(!mesh(form(0.570, 0.629, 0.9), 1, 0.849).no_worse_than(&before));
    }

    /// Of 323 030 elements 16 may be poor for a better worst one, where
    /// seven were; not 17, and in a mesh of 27 852 not 13 for 12.
    #[test]
    fn a_large_mesh_may_get_a_few_more_poor_elements() {
        let mesh = |ratio: f64, poor: usize, count: usize| Place {
            low: form(ratio, 0.16, 0.21),
            poor,
            count,
            sum: 0.8 * count as f64,
        };
        let before = mesh(0.0281, 7, 323_030);
        assert!(mesh(0.0554, 16, 323_030).no_worse_than(&before));
        assert!(!mesh(0.0554, 17, 323_030).no_worse_than(&before));
        assert!(!mesh(0.0280, 16, 323_030).no_worse_than(&before));
        let before = mesh(0.1030, 12, 27_852);
        assert!(mesh(0.2, 12, 27_852).no_worse_than(&before));
        assert!(!mesh(0.2, 13, 27_852).no_worse_than(&before));
    }

    /// What was refused at some floors is refused at higher ones of the
    /// angles, and has to be tried again at lower ones, at another floor of
    /// the radius ratio and with another care.
    #[test]
    fn higher_floors_cover_what_lower_ones_refused() {
        let floors = |ratio: f64, sharp: f64, care: Care| {
            Floors::of(&Place::of([form(ratio, sharp, 0.5)]), care)
        };
        let tried = floors(0.2, 0.3, Care::Usual);
        assert!(tried.covers(&tried));
        assert!(floors(0.3, 0.4, Care::Usual).covers(&tried));
        assert!(!floors(0.2, 0.2, Care::Usual).covers(&tried));
        assert!(!floors(0.6, 0.4, Care::Usual).covers(&tried));
        assert!(!floors(0.2, 0.3, Care::Mean).covers(&tried));
        assert!(!floors(0.2, 0.3, Care::Worst).covers(&tried));
        assert!(tried.for_angles().covers(&tried));
    }
}
