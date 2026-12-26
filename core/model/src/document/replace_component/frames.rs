// SPDX-License-Identifier: MIT
//! How the features of a replaced component are read as the replacement's
//! ([`feature_map`]), and how its mount frames are ([`FrameMap`],
//! mitcad#6931, mitcad#6933).
//!
//! A linked design's base feature stands for the other's; other features
//! go by name and type, then by their order among those of their type.
//!
//! A mount frame goes to the replacement's frame of the same name, the
//! frame's own (`mount.name`: `end_b`), whatever its joint origin is called
//! and wherever it is on the timeline: an inserted component's joint
//! origins are named `mount:<name>` with a number while the replaced
//! component's still have the names, so their names tell nothing. A design
//! linked with its components has its parts' frames on those parts, so a
//! frame is looked for
//!
//! 1. by its name in the component that stands for its own: the
//!    replacement for the replaced component, inside them the components
//!    [`InnerMap`] pairs;
//! 2. by its name in the whole of the replacement: on itself, then on the
//!    components placed in it, the nearest first. The reference's path then
//!    leads to the occurrence that has it;
//! 3. by order, among the frames left on both sides of the two components
//!    of 1. It is told apart ([`ReplaceMatch::Order`]): its row says that
//!    it should be checked.
//!
//! A frame of the replacement stands for one of the old ones only.
//!
//! The other features need no such rule: a linked skeleton's sketches and
//! construction geometry and a copy's features keep the names they have in
//! their design, without a number, whatever this design has.

use std::collections::{BTreeMap, BTreeSet};

use super::inner::{InnerMap, inner_paths, unnumbered};
use super::picks::put_for_mount;
use super::{InnerEdit, ReplaceMatch, mapped_reference};
use crate::assembly::inverse;
use crate::document::save_component::edit_def;
use crate::document::{DocState, Document};
use crate::features::joint::mount_of;
use crate::features::{FeatureDef, FeatureEntry, FrameOverride, GeomRef, GrooveKind};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// The own name of the mount frame a feature is; None for one that is
/// none.
fn frame_name(entry: &FeatureEntry) -> Option<String> {
    match &entry.def {
        FeatureDef::JointOrigin(def) => mount_of(unnumbered(&entry.name), def).map(|m| m.name),
        _ => None,
    }
}

/// Where a mount frame is: the occurrences from the replaced component or
/// the replacement down to the component it is in (none: on itself), and
/// its joint origin.
type Site = (Vec<OccurrenceUid>, FeatureUid);

/// A mount frame in one of its places, with its own name.
#[derive(Debug, Clone)]
struct Frame {
    at: Site,
    name: String,
}

/// The mount frames of the replaced component, and of the components
/// inside it, each with the replacement's that stands for it (see the
/// module documentation).
#[derive(Debug, Default)]
pub(super) struct FrameMap {
    /// The old frames, the nearest to the component first, each place's in
    /// timeline order; and the replacement's.
    olds: Vec<Frame>,
    news: Vec<Frame>,
    pairs: BTreeMap<Site, Paired>,
}

/// The replacement's frame that stands for an old one.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Paired {
    /// The path inside the replacement to the component it is on, and its
    /// joint origin.
    pub at: Site,
    pub how: ReplaceMatch,
    /// Not on the component that stands for the old one's (2. of the
    /// module documentation).
    pub elsewhere: bool,
}

impl FrameMap {
    pub(super) fn new(state: &DocState, old: ComponentUid, new: ComponentUid) -> Self {
        let a = &state.assembly;
        let mut named: BTreeMap<ComponentUid, Vec<(FeatureUid, String)>> = BTreeMap::new();
        for entry in &state.features {
            if let Some(name) = frame_name(entry) {
                named
                    .entry(entry.component)
                    .or_default()
                    .push((entry.uid, name));
            }
        }
        let frames_in = |top: ComponentUid| -> Vec<Frame> {
            let mut paths = vec![Vec::new()];
            paths.extend(inner_paths(a, top));
            paths.sort_by_key(Vec::len);
            let mut out = Vec::new();
            for tail in paths {
                let component = match tail.last() {
                    None => Some(top),
                    Some(o) => a.occurrence(*o).map(|o| o.component),
                };
                for (uid, name) in component.and_then(|c| named.get(&c)).into_iter().flatten() {
                    out.push(Frame {
                        at: (tail.clone(), *uid),
                        name: name.clone(),
                    });
                }
            }
            out
        };
        let (olds, news) = (frames_in(old), frames_in(new));
        let pairs = if olds.is_empty() || news.is_empty() {
            BTreeMap::new()
        } else {
            let map = InnerMap::new(a, old, new);
            pair_frames(&olds, &news, &|tail| {
                if tail.is_empty() {
                    Some((Vec::new(), ReplaceMatch::Name))
                } else {
                    map.path(a, new, tail)
                }
            })
        };
        Self { olds, news, pairs }
    }

    /// Whether the feature `uid` is a mount frame of the replaced component
    /// or of one inside it.
    pub(super) fn has(&self, uid: FeatureUid) -> bool {
        self.olds.iter().any(|f| f.at.1 == uid)
    }

    /// The replacement's frame for the joint origin `uid` read through
    /// `tail`, a path inside the replaced component (empty: its own), and
    /// how it was matched.
    pub(super) fn get(&self, tail: &[OccurrenceUid], uid: FeatureUid) -> Option<&Paired> {
        self.pairs.get(&(tail.to_vec(), uid))
    }

    /// The same for the frame called `name` there; one that no joint origin
    /// of the old component is goes to the replacement's of the name that no
    /// other has taken by it.
    fn named(&self, tail: &[OccurrenceUid], name: &str) -> Option<Paired> {
        if let Some(old) = self.olds.iter().find(|f| f.at.0 == tail && f.name == name) {
            return self.pairs.get(&old.at).cloned();
        }
        let taken = |site: &Site| {
            self.pairs
                .values()
                .any(|to| to.at == *site && to.how != ReplaceMatch::Order)
        };
        self.news
            .iter()
            .find(|f| f.name == name && !taken(&f.at))
            .map(|f| Paired {
                at: f.at.clone(),
                how: ReplaceMatch::Name,
                elsewhere: f.at.0 != tail,
            })
    }
}

/// The path inside the replacement that stands for one inside the replaced
/// component, and how it was matched.
type Land = (Vec<OccurrenceUid>, ReplaceMatch);

/// The [`Land`] of a path inside the replaced component; None without one.
type Counterpart<'a> = dyn Fn(&[OccurrenceUid]) -> Option<Land> + 'a;

/// The frames `olds` with those of `news` that stand for them: by name
/// where their place has its `counterpart`, then by name anywhere, then by
/// order at the counterpart.
fn pair_frames(
    olds: &[Frame],
    news: &[Frame],
    counterpart: &Counterpart<'_>,
) -> BTreeMap<Site, Paired> {
    let mut lands: BTreeMap<&[OccurrenceUid], Option<Land>> = BTreeMap::new();
    for old in olds {
        lands
            .entry(&old.at.0)
            .or_insert_with_key(|tail| counterpart(tail));
    }
    let land = |old: &Frame| lands.get(&old.at.0[..]).and_then(Option::as_ref);
    let mut pairs: BTreeMap<Site, Paired> = BTreeMap::new();
    let mut taken: BTreeSet<Site> = BTreeSet::new();
    let mut pair = |old: &Frame, rule: &dyn Fn(&Frame) -> bool, how, elsewhere| {
        if pairs.contains_key(&old.at) {
            return;
        }
        if let Some(new) = news.iter().find(|n| rule(n) && !taken.contains(&n.at)) {
            taken.insert(new.at.clone());
            let to = Paired {
                at: new.at.clone(),
                how,
                elsewhere,
            };
            pairs.insert(old.at.clone(), to);
        }
    };
    for old in olds {
        if let Some((tail, how)) = land(old) {
            pair(old, &|n| n.name == old.name && n.at.0 == *tail, *how, false);
        }
    }
    for old in olds {
        pair(old, &|n| n.name == old.name, ReplaceMatch::Name, true);
    }
    for old in olds {
        if let Some((tail, _)) = land(old) {
            pair(old, &|n| n.at.0 == *tail, ReplaceMatch::Order, false);
        }
    }
    pairs
}

/// The old component's features as the replacement's (see the module
/// documentation), but for its mount frames ([`FrameMap`]): a linked base
/// feature as the other's, then by name and type, then by order among the
/// features of a type.
pub(super) fn feature_map(
    state: &DocState,
    old: ComponentUid,
    new: ComponentUid,
) -> BTreeMap<FeatureUid, FeatureUid> {
    let link = |c: ComponentUid| {
        state
            .assembly
            .component(c)
            .and_then(|c| c.link.as_ref())
            .map(|l| l.feature)
    };
    let of = |c: ComponentUid| -> Vec<Item> {
        state
            .features
            .iter()
            .filter(|f| f.component == c && frame_name(f).is_none())
            .map(|f| Item {
                uid: f.uid,
                name: f.name.clone(),
                // A keyway and a ring's groove are one type, but neither
                // takes the other's place (mitcad#6886).
                kind: match &f.def {
                    FeatureDef::ShaftGroove(g) if g.kind == GrooveKind::Keyway => "keyway",
                    def => def.type_name(),
                },
            })
            .collect()
    };
    pair(link(old).zip(link(new)), &of(old), &of(new))
}

/// A feature as it is paired.
struct Item {
    uid: FeatureUid,
    name: String,
    kind: &'static str,
}

/// [`feature_map`] of the features `olds` and `news`, in timeline order,
/// `linked` the base features of two linked components.
fn pair(
    linked: Option<(FeatureUid, FeatureUid)>,
    olds: &[Item],
    news: &[Item],
) -> BTreeMap<FeatureUid, FeatureUid> {
    let mut pairs: BTreeMap<FeatureUid, FeatureUid> = linked.into_iter().collect();
    let mut taken: BTreeSet<FeatureUid> = pairs.values().copied().collect();
    for old in olds {
        if pairs.contains_key(&old.uid) {
            continue;
        }
        if let Some(new) = news
            .iter()
            .find(|n| n.name == old.name && n.kind == old.kind && !taken.contains(&n.uid))
        {
            pairs.insert(old.uid, new.uid);
            taken.insert(new.uid);
        }
    }
    // Those left, by order among those of their type.
    for old in olds {
        if pairs.contains_key(&old.uid) {
            continue;
        }
        if let Some(new) = news
            .iter()
            .find(|n| n.kind == old.kind && !taken.contains(&n.uid))
        {
            pairs.insert(old.uid, new.uid);
            taken.insert(new.uid);
        }
    }
    pairs
}

impl<K: Kernel> Document<K> {
    /// A reference that is no face, edge or vertex on the component that
    /// stands for its own ([`mapped_reference`]). A frame named on the
    /// component's derived part (`F7:mount(end_b)`) stays so while the other
    /// component's part gives a frame of that name. None for the other mount
    /// frames, which go by [`Document::frame_landing`].
    pub(super) fn pointed(
        &self,
        geometry: &GeomRef,
        features: &BTreeMap<FeatureUid, FeatureUid>,
    ) -> Option<GeomRef> {
        if let GeomRef::Mount { feature, name } = geometry
            && self.is_derived_part(*feature)
            && !features
                .get(feature)
                .is_some_and(|to| self.part_gives_frame(*to, name))
        {
            return None;
        }
        mapped_reference(geometry, features)
    }

    /// Where a mount frame read through `tail`, a path inside the replaced
    /// component, goes in the whole of the replacement ([`FrameMap`]): the
    /// path inside it, the joint origin there and how it was matched. A
    /// frame named on a derived part goes by its name. None for other
    /// geometry, and for a frame that nothing stands for.
    ///
    /// With it, for a frame found elsewhere than on the component that
    /// stands for its own: the transform from the old component's
    /// coordinates to those of the one that has it, as the two are placed
    /// in the replaced component and the replacement, for what the
    /// reference says in them ([`carried`]).
    pub(super) fn frame_landing(
        &self,
        geometry: &GeomRef,
        tail: &[OccurrenceUid],
        frames: &FrameMap,
    ) -> Option<(InnerEdit, Option<Transform>)> {
        let Paired { at, how, elsewhere } = match geometry {
            GeomRef::Datum(uid) => frames.get(tail, *uid).cloned()?,
            GeomRef::Mount { feature, name } if self.is_derived_part(*feature) => {
                frames.named(tail, name)?
            }
            _ => return None,
        };
        let (to, uid) = at;
        let carry =
            elsewhere.then(|| inverse(&self.path_transform(&to)).after(&self.path_transform(tail)));
        Some(((to, GeomRef::Datum(uid), how), carry))
    }

    fn is_derived_part(&self, uid: FeatureUid) -> bool {
        matches!(
            self.state.entry(uid).map(|e| &e.def),
            Some(FeatureDef::DerivedPart(_))
        )
    }

    /// Whether the feature `uid` takes a plane where it names the mount
    /// frame `mount` (`F7:mount(end_b)`), so that a joint origin can stand
    /// there (mitcad#6937). A derived part's frame is an axis (its z) and a
    /// point (its origin) too, a joint origin is not: with one there the
    /// feature would be refused, and the whole replacement with it.
    pub(super) fn takes_plane(&self, uid: FeatureUid, mount: &str) -> bool {
        let Some(position) = self.state.position(uid) else {
            return true;
        };
        let entry = &*self.state.features[position];
        let plane = serde_json::json!({"origin": [0.0, 0.0, 0.0], "normal": [0.0, 0.0, 1.0],
                                       "x_axis": [1.0, 0.0, 0.0]});
        let with_plane = edit_def(&entry.def, &mut |value| put_for_mount(value, mount, &plane));
        let Ok(Some(def)) = with_plane else {
            return true;
        };
        let with_plane = FeatureEntry {
            def,
            ..entry.clone()
        };
        // One that does not check as it is tells nothing.
        self.state.check_feature(position, &with_plane).is_ok()
            || self.state.check_feature(position, entry).is_err()
    }

    /// Whether the feature `uid` is a derived part with a mount frame
    /// `name`; one without a result may have it.
    fn part_gives_frame(&self, uid: FeatureUid, name: &str) -> bool {
        if !self.is_derived_part(uid) {
            return false;
        }
        let results = &self.result.results;
        let made = results
            .iter()
            .any(|r| r.uid == uid && r.status.is_ok() && r.output.is_some());
        !made || crate::features::derived_part::mount_frame(results, uid, name, "").is_ok()
    }
}

/// The mount frame a reference names, in words (`End B`); None for other
/// geometry.
pub(super) fn frame_of(state: &DocState, geometry: &GeomRef) -> Option<String> {
    match geometry {
        GeomRef::Datum(uid) => feature_frame(state, *uid),
        GeomRef::Mount { feature, name }
            if matches!(
                state.entry(*feature).map(|e| &e.def),
                Some(FeatureDef::DerivedPart(_))
            ) =>
        {
            Some(in_words(name))
        }
        _ => None,
    }
}

/// The mount frame the feature `uid` is, in words; None for one that is
/// none.
pub(super) fn feature_frame(state: &DocState, uid: FeatureUid) -> Option<String> {
    let entry = state.features.iter().find(|f| f.uid == uid)?;
    frame_name(entry).map(|name| in_words(&name))
}

/// A mount frame's name as people read it: `end_a` as `End A`. A `-`
/// between two letters or digits is a space, as `_` is; one that says a
/// side (`slot_x-_1`, beside `slot_x+_1`) stays: `Slot X- 1`.
fn in_words(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let plain = |at: Option<usize>| {
        at.and_then(|i| chars.get(i))
            .is_some_and(|c| c.is_alphanumeric())
    };
    let spaced: String = chars
        .iter()
        .enumerate()
        .map(|(i, c)| match c {
            '_' => ' ',
            '-' if plain(i.checked_sub(1)) && plain(Some(i + 1)) => ' ',
            other => *other,
        })
        .collect();
    let words: Vec<String> = spaced
        .split_whitespace()
        .map(|word| {
            let mut letters = word.chars();
            match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect(),
                None => String::new(),
            }
        })
        .collect();
    if words.is_empty() {
        name.to_owned()
    } else {
        words.join(" ")
    }
}

/// What became of a reference to the mount frame `old`, in words: on the
/// replacement's frame `new`, matched by name or by order, or in a
/// component matched by place; else marked (`inside`: it was on a
/// component inside the replaced one).
pub(super) fn frame_message(
    old: &str,
    new: Option<&str>,
    matched: Option<ReplaceMatch>,
    inside: bool,
) -> String {
    match matched {
        Some(ReplaceMatch::Name) => {
            format!("its mount frame {old} is the replacement's mount frame of the same name")
        }
        Some(ReplaceMatch::Geometry) => {
            format!("its mount frame {old} is the replacement's mount frame at the same place")
        }
        Some(ReplaceMatch::Order) => {
            let new = new.unwrap_or(old);
            format!(
                "the replacement has no mount frame {old}; the mount frame {new} takes its \
                 place, matched by order: check that it is the right one"
            )
        }
        None if inside => format!(
            "its mount frame {old} was on a component inside the replaced one; it stays, marked \
             as broken, until it is given new geometry"
        ),
        None => format!(
            "the replacement has no mount frame for {old}; it stays, marked as broken, until it \
             is given new geometry"
        ),
    }
}

/// What became of a pick of a derived part's mount frame `old` read as an
/// axis or a point, when only a joint origin stands for it in the
/// replacement (mitcad#6937), in words.
pub(super) fn no_axis_message(old: &str) -> String {
    format!(
        "the replacement's frame for the mount frame {old} is a joint origin, which gives a plane \
         but no axis and no point; it stays, marked as broken, until it is given new geometry"
    )
}

/// [`frame_message`] of a joint origin's direction along the frame `old`.
pub(super) fn frame_direction_message(
    old: &str,
    new: Option<&str>,
    matched: Option<ReplaceMatch>,
    inside: bool,
) -> String {
    match matched {
        Some(ReplaceMatch::Name) => format!(
            "its direction is along the mount frame {old}, the replacement's of the same name"
        ),
        Some(ReplaceMatch::Geometry) => format!(
            "its direction is along the mount frame {old}, the replacement's at the same place"
        ),
        Some(ReplaceMatch::Order) => {
            let new = new.unwrap_or(old);
            format!(
                "the replacement has no mount frame {old}; its direction is along the mount \
                 frame {new}, matched by order: check that it is the right one"
            )
        }
        None if inside => super::direction_message("mount frame", None, true),
        None => format!(
            "the replacement has no mount frame for its direction along {old}; the direction is \
             lost, and the joint fails until it is given a new one"
        ),
    }
}

/// A frame override in the coordinates `carry` leads to: the same frame
/// parts in the design. What it measures from the frame itself stays.
pub(super) fn carried(over: &FrameOverride, carry: &Transform) -> FrameOverride {
    if carry.is_identity() {
        return *over;
    }
    FrameOverride {
        origin: over.origin.map(|p| carry.apply_point(p)),
        z_axis: over.z_axis.map(|v| carry.apply_vector(v)),
        x_axis: over.x_axis.map(|v| carry.apply_vector(v)),
        ..*over
    }
}

/// What became of a reference that goes with an origin (its direction, an
/// offset's reference, a constraint row's second geometry) and is on
/// another component of the replacement than it now (mitcad#6933), in
/// words: the two have one path.
pub(super) fn apart_message(word: &str, direction: bool) -> String {
    if direction {
        return "its direction is on another component of the replacement than its origin; the \
                direction is lost, and the joint fails until it is given a new one"
            .to_owned();
    }
    format!(
        "its {word} is on another component of the replacement than the geometry it goes with; it \
         stays, marked as broken, until it is given new geometry"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(uid: u64, name: &str, kind: &'static str) -> Item {
        Item {
            uid: FeatureUid(uid),
            name: name.to_owned(),
            kind,
        }
    }

    fn path(tail: &[u32]) -> Vec<OccurrenceUid> {
        tail.iter().copied().map(OccurrenceUid).collect()
    }

    /// The frame `name`, the joint origin `uid`, on the component at `tail`.
    fn frame(tail: &[u32], uid: u64, name: &str) -> Frame {
        Frame {
            at: (path(tail), FeatureUid(uid)),
            name: name.to_owned(),
        }
    }

    /// Where the frames `olds` go, in their order: the path, the joint
    /// origin and how; `inside`: the paths that stand for each other.
    fn landed(
        olds: &[Frame],
        news: &[Frame],
        inside: &[(&[u32], &[u32], ReplaceMatch)],
    ) -> Vec<Option<(Vec<u32>, u64, ReplaceMatch)>> {
        let pairs = pair_frames(olds, news, &|tail| {
            if tail.is_empty() {
                return Some((Vec::new(), ReplaceMatch::Name));
            }
            inside
                .iter()
                .find(|(from, _, _)| path(from) == tail)
                .map(|(_, to, how)| (path(to), *how))
        });
        olds.iter()
            .map(|old| {
                pairs.get(&old.at).map(|to| {
                    let (tail, uid) = &to.at;
                    (tail.iter().map(|o| o.0).collect(), uid.0, to.how)
                })
            })
            .collect()
    }

    const NAME: ReplaceMatch = ReplaceMatch::Name;
    const PLACE: ReplaceMatch = ReplaceMatch::Geometry;
    const ORDER: ReplaceMatch = ReplaceMatch::Order;

    #[test]
    fn frames_pair_by_their_own_names_whatever_their_order() {
        assert_eq!(
            landed(
                &[frame(&[], 2, "end_a"), frame(&[], 3, "end_b")],
                &[frame(&[], 12, "end_b"), frame(&[], 13, "end_a")],
                &[],
            ),
            [Some((vec![], 13, NAME)), Some((vec![], 12, NAME))]
        );
    }

    #[test]
    fn a_frame_without_its_name_goes_by_order_among_the_frames_left() {
        assert_eq!(
            landed(
                &[
                    frame(&[], 1, "end_a"),
                    frame(&[], 2, "end_b"),
                    frame(&[], 3, "side"),
                ],
                &[frame(&[], 12, "outlet"), frame(&[], 13, "end_a")],
                &[],
            ),
            [
                Some((vec![], 13, NAME)),
                // Not the one end_a took.
                Some((vec![], 12, ORDER)),
                // One frame fewer: nothing stands for the last.
                None,
            ]
        );
    }

    #[test]
    fn a_frame_not_on_the_paired_component_is_found_in_the_whole_before_the_order() {
        // On a component inside the replacement, though the replacement has
        // a frame of its own left.
        assert_eq!(
            landed(
                &[frame(&[], 1, "end_b"), frame(&[], 2, "end_a")],
                &[
                    frame(&[], 11, "outlet"),
                    frame(&[21], 12, "end_a"),
                    frame(&[21, 22], 13, "end_b"),
                ],
                &[],
            ),
            [Some((vec![21, 22], 13, NAME)), Some((vec![21], 12, NAME))]
        );
        // From a component inside the replaced one, with a counterpart or
        // without, to the replacement itself; what it takes is not free for
        // a frame that would go there by order.
        for inside in [&[(&[5][..], &[25][..], NAME)][..], &[]] {
            assert_eq!(
                landed(
                    &[frame(&[], 1, "inlet"), frame(&[5], 2, "end_b")],
                    &[frame(&[], 11, "end_b"), frame(&[25], 12, "outlet")],
                    inside,
                ),
                [None, Some((vec![], 11, NAME))]
            );
        }
        // From one component inside to another.
        assert_eq!(
            landed(
                &[frame(&[5], 1, "end_b")],
                &[frame(&[25], 11, "outlet"), frame(&[26], 12, "end_b")],
                &[(&[5], &[25], NAME)],
            ),
            [Some((vec![26], 12, NAME))]
        );
    }

    #[test]
    fn the_paired_component_comes_first_and_a_frame_stands_for_one() {
        // The same name on both: each stays in its place, the path's match
        // is said.
        assert_eq!(
            landed(
                &[frame(&[], 1, "seat"), frame(&[5], 2, "seat")],
                &[frame(&[], 11, "seat"), frame(&[25], 12, "seat")],
                &[(&[5], &[25], PLACE)],
            ),
            [Some((vec![], 11, NAME)), Some((vec![25], 12, PLACE))]
        );
        // One of the name for two: the other is left.
        assert_eq!(
            landed(
                &[frame(&[5], 2, "seat"), frame(&[6], 2, "seat")],
                &[frame(&[], 11, "seat")],
                &[],
            ),
            [Some((vec![], 11, NAME)), None]
        );
    }

    #[test]
    fn a_frame_override_keeps_its_place_in_the_design() {
        // Into a component placed 10 up, turned a quarter about x: its y is
        // the old z, its z the old -y.
        let placed = Transform::translation([0.0, 0.0, 10.0]).after(
            &Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_2).unwrap(),
        );
        let over = FrameOverride {
            origin: Some([1.0, 2.0, 13.0]),
            z_axis: Some([0.0, 0.0, -1.0]),
            x_axis: None,
            shift: Some([0.0, 0.0, 4.0]),
            relative: None,
            thread_end: false,
        };
        let to = carried(&over, &inverse(&placed));
        let near = |a: Option<[f64; 3]>, b: [f64; 3]| {
            a.is_some_and(|a| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9))
        };
        assert!(near(to.origin, [1.0, 3.0, -2.0]), "{to:?}");
        assert!(near(to.z_axis, [0.0, -1.0, 0.0]), "{to:?}");
        assert_eq!((to.x_axis, to.shift), (None, over.shift));
        assert_eq!(carried(&over, &Transform::IDENTITY), over);
    }

    #[test]
    fn other_features_pair_by_name_and_type_then_by_order() {
        let olds = [
            item(1, "Base1", "base"),
            item(2, "Low", "construction_plane"),
            item(3, "High", "construction_plane"),
            item(4, "Sketch1", "sketch"),
            item(5, "Sketch2", "sketch"),
        ];
        let news = [
            item(11, "High", "construction_plane"),
            item(12, "Sketch9", "sketch"),
            item(13, "Low", "construction_plane"),
            item(14, "Base2", "base"),
        ];
        let map = pair(Some((FeatureUid(1), FeatureUid(14))), &olds, &news);
        let to = |uid: u64| map.get(&FeatureUid(uid)).map(|to| to.0);
        assert_eq!(
            [to(1), to(2), to(3), to(4), to(5)],
            [Some(14), Some(13), Some(11), Some(12), None]
        );
    }

    #[test]
    fn a_frame_is_named_in_words() {
        for (name, words) in [
            ("end_a", "End A"),
            ("end-b", "End B"),
            ("seat", "Seat"),
            ("slot_x+_1", "Slot X+ 1"),
            ("slot_x-_1", "Slot X- 1"),
            ("_", "_"),
        ] {
            assert_eq!(in_words(name), words, "{name}");
        }
    }
}
