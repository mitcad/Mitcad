// SPDX-License-Identifier: MIT
//! Which of a component's mount frames a placement takes when that is left
//! to MitCad (mitcad#7310; `reference/linked-designs.md`, "The frame that
//! fits"): a placement's `frame_choice`, `fit`.
//!
//! Every frame is compared with what was picked, and one is taken in this
//! order:
//!
//! 1. a threaded end whose thread goes with the one there;
//! 2. an end that fits there by its diameter;
//! 3. the first frame of a kind that goes on what was picked: for a place
//!    with a thread the first threaded end of its side, though its size does
//!    not fit;
//! 4. the first frame, which the placement then refuses in words.
//!
//! What the pick offers, the hole of a collar whose outer edge was clicked
//! too, is read in `mount_ends.rs`; what a hole asks for in `hole_way.rs`;
//! what fits in `mount_size.rs`. An end fits in the size it has or, when its
//! size may follow the hole, in another it has. A size it has goes before
//! another, the side picked before the other, and of equals the first frame.
//!
//! What the target alone decides today goes first and stays: a groove's
//! frame, the edge frames of boards, and a foot on a grid or a flat face.
//!
//! The choice rewrites the placement: it names the frame taken and, for the
//! other side of the end picked, its rim. All that follows (the size, the
//! joint, its seat) is then as if the two had been picked by hand.

use std::sync::Arc;

use serde::Deserialize;

use super::hole_way::{Goes, HoleFound, HoleIs};
use super::mount_ends::PickedEnd;
use super::mount_size::{
    Kind, Measure, SizeChoice, SizeFits, SizedDesign, Sizes, fits, hole_thread, kept_size, measure,
};
use super::mounts::{Aim, MountAt, MountInput, MountOptions, MountSource, listed_mounts};
use super::{DocState, Document, ModelError};
use crate::features::geom_ref::GeomRef;
use crate::features::joint::{MountKind, MountSpec};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::transform::Transform;

/// How a placement chooses the component's mount frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameChoice {
    /// The one that fits what was picked.
    Fit,
}

/// Why a mount frame was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameBy {
    /// Its thread goes with the one there.
    Thread,
    /// It fits there by its diameter.
    Diameter,
    /// It is the first of a kind that goes there.
    Kind,
    /// None goes there: it is the component's first.
    First,
}

impl FrameBy {
    /// Its name in the queries' answers.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Thread => "thread",
            Self::Diameter => "diameter",
            Self::Kind => "kind",
            Self::First => "first",
        }
    }
}

/// Why a placement took the frame it did, with the thread or the diameter
/// (mm) of the hole or the round end that chose it, and where that is when
/// it is the other side of the end picked.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameChosen {
    pub by: FrameBy,
    pub thread: Option<String>,
    pub diameter: Option<f64>,
    pub place: Option<GeomRef>,
}

impl FrameChosen {
    fn by(by: FrameBy) -> Self {
        Self {
            by,
            thread: None,
            diameter: None,
            place: None,
        }
    }

    fn fitting(hole: &HoleIs) -> Self {
        match hole {
            HoleIs::Threaded(thread, diameter) => Self {
                by: FrameBy::Thread,
                thread: Some(hole_thread(thread)),
                diameter: *diameter,
                place: None,
            },
            HoleIs::Plain(diameter) => Self {
                by: FrameBy::Diameter,
                thread: None,
                diameter: Some(*diameter),
                place: None,
            },
        }
    }
}

/// A placement with its frame chosen: the placement by that frame, why it
/// was taken (None: the placement did not ask), and why the size it keeps
/// does not fit there.
pub(super) struct Taken {
    pub mount: MountInput,
    pub chosen: Option<FrameChosen>,
    problem: Option<String>,
}

/// A mount frame of the component, with what it puts in a hole and its sizes
/// (for a round one), and the size it has.
struct Candidate {
    feature: FeatureUid,
    spec: MountSpec,
    sizes: Option<Arc<Sizes>>,
    now: Option<Measure>,
}

impl Candidate {
    fn kind(&self) -> Option<&Kind> {
        self.sizes.as_ref()?.kind.as_ref()
    }

    fn goes(&self) -> Option<Goes> {
        self.kind().map(Kind::goes)
    }

    fn is_flat(&self) -> bool {
        matches!(
            self.spec.kind,
            MountKind::Face | MountKind::Grid | MountKind::Foot
        )
    }

    /// Whether its kind goes at an end: a shaft into a hole, a hole onto a
    /// round end, either on a bare axis.
    fn goes_at(&self, end: &PickedEnd) -> bool {
        match self.spec.kind {
            MountKind::Shaft => end.hole != Some(false),
            MountKind::Hole => end.hole != Some(true),
            MountKind::Face | MountKind::Grid | MountKind::Foot => false,
        }
    }
}

/// What each end of the pick asks of each kind of end, read once.
struct Asked<'a, K: Kernel> {
    doc: &'a Document<K>,
    input: &'a MountInput,
    label: &'a str,
    placement: Transform,
    ends: &'a [PickedEnd],
    read: Vec<(usize, Goes, Option<HoleFound>)>,
}

impl<K: Kernel> Asked<'_, K> {
    fn hole(&mut self, end: usize, goes: Goes) -> Option<HoleIs> {
        let known = self
            .read
            .iter()
            .position(|(at, of, _)| (*at, *of) == (end, goes));
        let at = match known {
            Some(at) => at,
            None => {
                let judged = MountInput {
                    frame: None,
                    at: picked_at(self.input, &self.ends[end], &self.placement, true),
                    rotate: None,
                    offset: None,
                    gap: None,
                    flip: false,
                    size: None,
                    frame_choice: None,
                    size_kept: Vec::new(),
                    aim: None,
                };
                // (A pick the placement refuses asks for nothing.)
                let found = self.doc.hole_for(&judged, self.label, goes).ok().flatten();
                self.read.push((end, goes, found));
                self.read.len() - 1
            }
        };
        self.read[at].2.as_ref().map(|found| found.hole.clone())
    }
}

/// The two sides of a round end ([`Document::end_sides`]).
#[derive(Debug, Clone, PartialEq)]
pub struct EndSides {
    pub hole: MountAt,
    pub outside: MountAt,
    /// The click was on the hole, or on the ring nearer to it.
    pub hole_first: bool,
}

/// The pick of one end of what was clicked: the click itself, or the other
/// side's rim, seen from outside it. `placement` puts the picked component's
/// coordinates in the active component's, as shown (`Aim::seen`).
fn picked_at(
    input: &MountInput,
    end: &PickedEnd,
    placement: &Transform,
    from_outside: bool,
) -> MountAt {
    let mut at = input.at.clone();
    if let Some(geometry) = &end.geometry {
        at.geometry = Some(geometry.clone());
        at.frame = None;
    }
    if (from_outside || end.one_way)
        && let Some(out) = end.out
    {
        at.toward = Some(placement.apply_vector(out));
    }
    at
}

/// The placement left as it was asked for, its frame the first or the one
/// the target chooses. A size that a person set stays.
fn as_asked(input: &MountInput, by: FrameBy, first: Option<&MountSpec>) -> Taken {
    let mut mount = input.clone();
    if first.is_some_and(|spec| input.size_kept.contains(&spec.name)) {
        mount.size = None;
    }
    Taken {
        mount,
        chosen: Some(FrameChosen::by(by)),
        problem: None,
    }
}

impl<K: Kernel> Document<K> {
    /// The two sides of the round end that a pick is at, its hole and its
    /// round outside, each as a pick of its own seen from outside the end;
    /// None where the pick is at no such end. The hole's rim and its wall,
    /// the outer edge and the ring between them are all picks of it.
    pub fn end_sides(&self, at: &MountAt) -> Option<EndSides> {
        let input = MountInput {
            frame: None,
            at: at.clone(),
            rotate: None,
            offset: None,
            gap: None,
            flip: false,
            size: None,
            frame_choice: None,
            size_kept: Vec::new(),
            aim: None,
        };
        let (aim, placement) = self.mount_aim(&input, "").ok()?;
        let offers = self.pick_offers(&aim);
        let side = |hole: bool| {
            let end = offers.ends.iter().find(|end| end.hole == Some(hole))?;
            Some(picked_at(&input, end, &placement, true))
        };
        Some(EndSides {
            hole: side(true)?,
            outside: side(false)?,
            hole_first: offers.ends.first()?.hole == Some(true),
        })
    }

    /// A placement with its frame chosen as `frame_choice` asks; as it is
    /// when it names its frame or does not ask.
    pub(super) fn choose_frame(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
        input: &MountInput,
    ) -> Result<Taken, ModelError> {
        if input.frame.is_some() || input.frame_choice.is_none() {
            return Ok(Taken {
                mount: input.clone(),
                chosen: None,
                problem: None,
            });
        }
        let sized = self.sized_design(source, options)?;
        let SizedDesign { design, label, .. } = &sized;
        let given = options.map(|o| o.parameters);
        let base = self.in_options(design, label, sized.config.as_deref(), given)?;
        let mut listed = listed_mounts(&base);
        if let Some(own) = &sized.frames {
            listed.retain(|(_, spec)| own.contains(&spec.name));
        }
        let first = listed.first().map(|(_, spec)| spec.clone());
        let asked = |by| as_asked(input, by, first.as_ref());
        // A groove takes the frame made for it (mitcad#6397).
        if self.sized_by_groove(&base, input) {
            return Ok(asked(FrameBy::Kind));
        }
        // (A pick that is nowhere is the placement's to refuse.)
        let Ok((aim, _)) = self.mount_aim(input, label) else {
            return Ok(asked(FrameBy::First));
        };
        // (The way out of an end is given as a click's is: as shown.)
        let placement = aim.seen;
        let offers = self.pick_offers(&aim);
        let foot = first.as_ref().is_some_and(|f| f.kind == MountKind::Foot);
        if foot && (offers.flat || self.foot_on_grid(&aim, &aim.geometry)) {
            return Ok(asked(FrameBy::Kind));
        }
        if offers.flat && self.board_edge(&base, label, input, &aim, &listed)? {
            return Ok(asked(FrameBy::Kind));
        }
        // (Its sizes are read as its design lists it, in no row.)
        let unsized_specs = listed_mounts(design);
        let candidates: Vec<Candidate> = listed
            .into_iter()
            .map(|(feature, spec)| {
                let known = unsized_specs.iter().find(|(uid, _)| *uid == feature);
                let of = known.map_or(&spec, |(_, spec)| spec);
                let sizes = matches!(spec.kind, MountKind::Shaft | MountKind::Hole)
                    .then(|| self.sizes_of(design, label, sized.key, feature, of));
                let now = sizes
                    .as_ref()
                    .and_then(|sizes| sizes.kind.as_ref())
                    .and_then(|kind| measure(&base, kind, feature, &base.parameters));
                Candidate {
                    feature,
                    spec,
                    sizes,
                    now,
                }
            })
            .collect();
        let mut holes = Asked {
            doc: self,
            input,
            label,
            placement,
            ends: &offers.ends,
            read: Vec::new(),
        };
        let take = |end: &PickedEnd, frame: &Candidate, chosen: FrameChosen, problem| {
            let kept = input.size_kept.contains(&frame.spec.name);
            Ok(Taken {
                mount: MountInput {
                    frame: Some(frame.spec.name.clone()),
                    at: picked_at(input, end, &placement, false),
                    size: input.size.filter(|_| !kept),
                    ..input.clone()
                },
                chosen: Some(FrameChosen {
                    place: end.geometry.clone(),
                    ..chosen
                }),
                problem,
            })
        };

        // 1 and 2: the best of the ends that fit.
        let mut best: Option<((bool, SizeFits), usize, usize, HoleIs)> = None;
        for (e, end) in offers.ends.iter().enumerate() {
            for (f, frame) in candidates.iter().enumerate() {
                let (Some(kind), true) = (frame.kind(), frame.goes_at(end)) else {
                    continue;
                };
                let Some(hole) = holes.hole(e, kind.goes()) else {
                    continue;
                };
                let follows = input.size.is_some() && !input.size_kept.contains(&frame.spec.name);
                let others = || match &frame.sizes {
                    Some(sizes) if follows => self.other_sizes(design, sizes, frame.feature, &base),
                    _ => Vec::new(),
                };
                let Some(size) = fits(kind, &hole, frame.now.as_ref(), others) else {
                    continue;
                };
                let rank = (matches!(hole, HoleIs::Plain(_)), size);
                // (The first of equals stays.)
                if best.as_ref().is_none_or(|(least, ..)| rank < *least) {
                    best = Some((rank, e, f, hole));
                }
            }
        }
        if let Some((_, e, f, hole)) = best {
            let chosen = FrameChosen::fitting(&hole);
            return take(&offers.ends[e], &candidates[f], chosen, None);
        }

        // 3: by its kind, at a thread the threaded end of its side.
        let mut unfit = |e: usize, frame: &Candidate, threaded: bool| {
            let goes = frame.goes().filter(|_| frame.now.is_some())?;
            let hole = holes.hole(e, goes)?;
            (matches!(hole, HoleIs::Threaded(..)) || !threaded)
                .then(|| kept_size(label, &hole, goes))
        };
        for (e, end) in offers.ends.iter().enumerate() {
            for frame in candidates.iter().filter(|frame| frame.goes_at(end)) {
                if matches!(frame.goes(), Some(Goes::Pipe(_) | Goes::Screw))
                    && let Some(problem) = unfit(e, frame, true)
                {
                    let chosen = FrameChosen::by(FrameBy::Kind);
                    return take(end, frame, chosen, Some(problem));
                }
            }
        }
        if offers.flat {
            let at = |frame: &Candidate| offers.ends.iter().position(|end| frame.goes_at(end));
            let found = candidates
                .iter()
                .enumerate()
                .find(|(_, frame)| frame.is_flat() || at(frame).is_some());
            return match found {
                None => Ok(asked(FrameBy::First)),
                // (By the first the placement stays as it is.)
                Some((0, frame)) if frame.is_flat() => Ok(asked(FrameBy::Kind)),
                Some((_, frame)) => {
                    let end = at(frame).map(|e| &offers.ends[e]);
                    let flat = PickedEnd::default();
                    take(
                        end.unwrap_or(&flat),
                        frame,
                        FrameChosen::by(FrameBy::Kind),
                        None,
                    )
                }
            };
        }
        for (e, end) in offers.ends.iter().enumerate() {
            if let Some(frame) = candidates.iter().find(|frame| frame.goes_at(end)) {
                let kept = input.size_kept.contains(&frame.spec.name);
                let problem = kept.then(|| unfit(e, frame, false)).flatten();
                return take(end, frame, FrameChosen::by(FrameBy::Kind), problem);
            }
        }
        // A grid seen through or past its cells.
        if self.foot_on_grid(&aim, &aim.geometry)
            && let Some(foot) = candidates.iter().find(|f| f.spec.kind == MountKind::Foot)
        {
            let chosen = FrameChosen::by(FrameBy::Kind);
            return take(&PickedEnd::default(), foot, chosen, None);
        }
        Ok(asked(FrameBy::First))
    }

    /// The size of the frame taken ([`Document::size_by_hole`]), or why the
    /// one it keeps does not fit.
    pub(super) fn size_of_taken(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
        taken: &Taken,
    ) -> Result<SizeChoice, ModelError> {
        let SizeChoice { size, problem } = self.size_by_hole(source, options, &taken.mount)?;
        let problem = match size {
            Some(_) => problem,
            None => problem.or_else(|| taken.problem.clone()),
        };
        Ok(SizeChoice { size, problem })
    }

    /// Whether a board goes beside the one picked by their edges
    /// (mitcad#3997), which chooses its frame.
    fn board_edge(
        &self,
        base: &DocState,
        label: &str,
        input: &MountInput,
        aim: &Aim<'_>,
        listed: &[(FeatureUid, MountSpec)],
    ) -> Result<bool, ModelError> {
        let boards = listed.iter().any(|(_, spec)| spec.kind == MountKind::Grid);
        if !boards || input.flip || aim.rotate.abs() >= 1e-12 {
            return Ok(false);
        }
        let mounts = self.design_mounts(base, label)?;
        Ok(self.edge_target(&mounts, aim, &aim.geometry).is_some())
    }
}
