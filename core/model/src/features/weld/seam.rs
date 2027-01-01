// SPDX-License-Identifier: MIT
//! A groove weld's joint between two faces that look at each other across a
//! seam (mitcad#6562; reference/solid-features.md "Groove welds along seams and
//! gaps"): the two lips of one rolled part, or two parts set
//! apart by their root gap.
//!
//! The joint edge is an edge of the first part between a *lip* (its contact
//! face, the face that looks across the seam) and a side face. A ray from
//! just inside the lip, along its normal and just below the side face, must
//! leave the lip and next enter the other part's (or the same part's)
//! material through a face that looks back: the *lip across*. So a corner,
//! an edge with nothing in front of it and a face hidden behind another are
//! no seam. The ray is tried at places all along the edge, so that a lip
//! that ends before the edge does is no seam either.
//!
//! Lips that open outwards (a rolled sheet's) lean back from the ray: square
//! to one lip it climbs, and over a gap of some millimetres it leaves above
//! the other lip's edge. The lip across is then found by a ray deeper down
//! the lip, and the ray just below the side face runs midway between the two
//! lips' normals, level across the seam. (Where the side faces are out of
//! line that ray passes over the lower part: still no seam from that edge.)
//!
//! The groove stands midway between the lips. The lips need not be parallel:
//! a rolled sheet's stand square to its faces and so open outwards. The
//! groove's root is as wide as the lips are apart at the groove's depth (or
//! the root gap, where that is wider: root gaps that differ on the joint's
//! two sides then share the lips' distance as they are to each other,
//! mitcad#6702, so that the root is as wide as both), and its mouth at least
//! as wide as the lips are there, so that the bead fills the whole gap to its depth. Where
//! the side faces rise beside the seam (a tube's bore), the mouth is raised
//! to where the groove's flanks come out of them, so that no metal is left
//! over the bead.
//!
//! With a gap depth (mitcad#8210) the gap between the lips is the slot below
//! the groove: from the root down to that depth it is as wide as the lips are
//! apart there, or as the root gap where that is wider.

use mitcad_vec3::{add, distance, dot, scale, sub, unit};

use super::super::face_refs::kernel_error;
use super::{
    FACE_PROBE, Joint, Miss, ON_PART, Part, Path, SAME_POINT, STEP, Section, V3, Values, across,
    contour, curve_path,
};
use crate::assembly::inverse;
use crate::datum::PathParameter;
use crate::kernel::Kernel;
use crate::profile::SketchFrame;
use crate::topo::{EdgeName, FaceName};

/// The widest gap (mm) taken for a seam whatever the groove's depth.
pub(super) const SEAM_GAP: f64 = 10.0;
/// The widest gap taken for a seam, in groove depths.
pub(super) const GAP_DEPTHS: f64 = 3.0;
/// How squarely the lips must look at each other: the least cosine between
/// one's normal and the other's turned back (45 degrees).
const FACING: f64 = std::f64::consts::FRAC_1_SQRT_2;
/// Where along the joint edge the seam is looked at, as fractions of its
/// length, the ends a little inside it (the middle is looked at first).
const PLACES: [f64; 4] = [0.0, 0.25, 0.75, 1.0];
/// The most times a point is taken onto a lip and back into the section's
/// line at its depth.
const LIP_ROUNDS: usize = 12;

/// What a joint across a seam adds to a joint edge.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Seam {
    /// The unit vector across the seam midway between the lips' normals,
    /// from the first lip to the one across, at the path's start.
    across: V3,
    /// The lip across at places along the path (mm along it), the middle
    /// first.
    lips: Vec<(f64, FaceName)>,
}

/// The two parts, the first the one whose edge is welded; one part twice
/// for a seam of its own.
pub(super) type Pair<'a, S> = (&'a Part<S>, &'a Part<S>);

/// The widest gap (mm) this groove is laid across.
pub(super) fn widest(values: &Values) -> f64 {
    super::widest_gap(values.size).max(values.root())
}

/// The lip across the seam at a point.
struct LipAcross {
    face: FaceName,
    /// How far across it is, mm.
    gap: f64,
    /// Its outward normal there.
    normal: V3,
}

impl<S> Part<S> {
    /// The face of the part nearest `p` within [`ON_PART`] of it, but for
    /// the face `but`, with its normal there.
    fn face_at<K: Kernel<Shape = S>>(
        &self,
        k: &K,
        p: V3,
        but: Option<&FaceName>,
    ) -> Result<Option<(FaceName, V3)>, String> {
        let mut best: Option<(f64, FaceName, V3)> = None;
        for info in k.faces(&self.shape).map_err(kernel_error)? {
            let Some(name) = info.names.first().and_then(|n| n.parse::<FaceName>().ok()) else {
                continue;
            };
            if but == Some(&name) {
                continue;
            }
            let Some((q, normal)) = self.foot(k, &name, p) else {
                continue;
            };
            let d = distance(q, p);
            if d <= ON_PART && best.as_ref().is_none_or(|(b, ..)| d < *b) {
                best = Some((d, name, normal));
            }
        }
        Ok(best.map(|(_, name, normal)| (name, normal)))
    }

    /// Where the lip `face` is at `depth` along `y` from `p`: how far along
    /// `x`, with the lip's point and normal there.
    fn lip_at<K: Kernel<Shape = S>>(
        &self,
        k: &K,
        face: &FaceName,
        (p, x, y): (V3, V3, V3),
        depth: f64,
    ) -> Option<(f64, V3, V3)> {
        let level = add(p, scale(y, depth));
        let mut off = 0.0;
        let mut found = None;
        for _ in 0..LIP_ROUNDS {
            let (q, normal) = self.foot(k, face, add(level, scale(x, off)))?;
            let next = dot(sub(q, p), x);
            found = Some((next, q, normal));
            if (next - off).abs() < 1e-9 {
                break;
            }
            off = next;
        }
        found
    }
}

/// The lip across the seam from the lip `contact` of the first part at the
/// point `at` of its edge (the lip's normal `nf`, the side face's `ng`):
/// looked for just under the side face, at most `reach` mm away, for a
/// groove `size` deep.
fn lip_across<K: Kernel>(
    k: &K,
    pair: Pair<'_, K::Shape>,
    contact: &FaceName,
    (at, nf, ng): (V3, V3, V3),
    (size, reach): (f64, f64),
) -> Result<Option<LipAcross>, String> {
    let Some(into) = across(scale(ng, -1.0), nf) else {
        return Ok(None);
    };
    let below = FACE_PROBE.min(size / 2.0);
    let look = |depth: f64, way: V3| {
        let start = add(at, scale(into, depth));
        lip_along(k, pair, contact, (start, nf, way), reach)
    };
    if let Some(lip) = look(below, nf)? {
        return Ok(Some(lip));
    }
    // Lips that open outwards: how the other one leans, read as deep down
    // as the groove goes, then across midway between them.
    for depth in [size / 2.0, size - STEP] {
        if depth <= below {
            continue;
        }
        if let Some(leaning) = look(depth, nf)? {
            return match unit(sub(nf, leaning.normal)) {
                Some(way) => look(below, way),
                None => Ok(None),
            };
        }
    }
    Ok(None)
}

/// The lip across the seam from the point `start` of the lip `contact` (its
/// normal `nf`) along the unit vector `way`, at most `reach` mm away.
fn lip_along<K: Kernel>(
    k: &K,
    (part, other): Pair<'_, K::Shape>,
    contact: &FaceName,
    (start, nf, way): (V3, V3, V3),
    reach: f64,
) -> Result<Option<LipAcross>, String> {
    let from = sub(start, scale(way, STEP));
    let length = reach + 2.0 * STEP;
    let to = add(from, scale(way, length));
    // How far beyond the lip each crossing is, and whether it enters.
    let beyond = |crossings: Vec<(f64, bool)>| -> Vec<(f64, bool)> {
        crossings
            .into_iter()
            .map(|(t, enters)| (t * length - STEP, enters))
            .filter(|(s, _)| *s >= -ON_PART)
            .collect()
    };
    let own = beyond(part.crossings(k, from, to)?);
    // Out of the first part's own material at the lip: not a corner.
    if !own.iter().any(|(s, enters)| !enters && *s <= ON_PART) {
        return Ok(None);
    }
    let own_next = own.iter().find(|(_, enters)| *enters).map(|(s, _)| *s);
    let one_part = part.is(other);
    let gap = if one_part {
        own_next
    } else {
        // The other part's first face, with nothing of the first part's
        // before it.
        match beyond(other.crossings(k, from, to)?).first() {
            Some((s, true)) if own_next.is_none_or(|o| o >= *s - ON_PART) => Some(*s),
            _ => None,
        }
    };
    let Some(gap) = gap.filter(|gap| *gap <= reach + ON_PART) else {
        return Ok(None);
    };
    let hit = add(from, scale(way, gap + STEP));
    let Some((face, normal)) = other.face_at(k, hit, one_part.then_some(contact))? else {
        return Ok(None);
    };
    if dot(normal, nf) > -FACING {
        return Ok(None);
    }
    Ok(Some(LipAcross {
        face,
        gap: gap.max(0.0),
        normal,
    }))
}

/// The joint across a seam along `edge` of the first part, or why there is
/// none. `reach` is how far across the seam is looked for, at least
/// [`widest`] (a gap found wider than that is refused as such); `length` the
/// edge's length when known.
pub(super) fn seam_of<K: Kernel>(
    k: &K,
    values: &Values,
    (part, other): Pair<'_, K::Shape>,
    edge: &EdgeName,
    length: Option<f64>,
    reach: f64,
) -> Result<Result<Joint, Miss>, String> {
    let [f0, f1] = edge.faces();
    if f0 == f1 {
        return Ok(Err(Miss::NoSeam));
    }
    let widest = widest(values);
    let reach = reach.max(widest);
    // In the edge's middle first, before a curved edge is read all along.
    let curve = part.curve(k, edge)?;
    let simple = Path::of(&curve);
    let middle = match &simple {
        Some(path) => path.point(path.length() / 2.0),
        None => {
            let names = std::slice::from_ref(edge);
            match k.path_point(&part.shape, names, PathParameter::Fraction(0.5)) {
                Ok(at) => part.out.apply_point(at.point),
                Err(_) => return Ok(Err(Miss::Curved)),
            }
        }
    };
    let (Some(n0), Some(n1)) = (part.normal(k, f0, middle), part.normal(k, f1, middle)) else {
        return Ok(Err(Miss::NoSeam));
    };
    let mut nearest: Option<(LipAcross, &FaceName, &FaceName, V3, V3)> = None;
    for (contact, side, nf, ng) in [(f0, f1, n0, n1), (f1, f0, n1, n0)] {
        let found = lip_across(
            k,
            (part, other),
            contact,
            (middle, nf, ng),
            (values.size, reach),
        )?;
        if let Some(lip) = found
            && nearest.as_ref().is_none_or(|(n, ..)| lip.gap < n.gap)
        {
            nearest = Some((lip, contact, side, nf, ng));
        }
    }
    let Some((lip, contact, side, nf, ng)) = nearest else {
        return Ok(Err(Miss::NoSeam));
    };
    if lip.gap > widest + ON_PART {
        return Ok(Err(Miss::WideGap));
    }
    let path = match simple {
        Some(path) => path,
        None => match curve_path(k, part, edge, length)? {
            Some(path) => path,
            None => return Ok(Err(Miss::Curved)),
        },
    };
    let length = path.length();
    let half = length / 2.0;
    let mut lips = vec![(half, lip.face.clone())];
    let inset = STEP.min(length / 10.0);
    for f in PLACES {
        let s = (f * length).clamp(inset, length - inset);
        let p = path.point(s);
        let (Some(nf), Some(ng)) = (part.normal(k, contact, p), part.normal(k, side, p)) else {
            return Ok(Err(Miss::NoSeam));
        };
        match lip_across(k, (part, other), contact, (p, nf, ng), (values.size, reach))? {
            Some(lip) if lip.gap > widest + ON_PART => return Ok(Err(Miss::WideGap)),
            Some(lip) => lips.push((s, lip.face)),
            None => return Ok(Err(Miss::NoSeam)),
        }
    }
    let Some(over) = across(sub(nf, lip.normal), path.tangent(half)) else {
        return Ok(Err(Miss::NoSeam));
    };
    let back = inverse(&path.motion(half));
    let start = |v: V3| unit(back.apply_vector(v)).unwrap_or(v);
    Ok(Ok(Joint {
        edge: edge.clone(),
        contact: contact.clone(),
        nf: start(nf),
        ng: start(ng),
        read_at: half,
        seam: Some(Seam {
            across: start(over),
            lips,
        }),
        gap: 0.0,
        path,
    }))
}

/// A groove's section at the start of a joint across a seam, checked against
/// the parts.
pub(super) fn groove_section<K: Kernel>(
    k: &K,
    values: &Values,
    joint: &Joint,
    seam: &Seam,
    (part, other): Pair<'_, K::Shape>,
) -> Result<Result<Section, Miss>, String> {
    let size = values.size;
    let x0 = seam.across;
    let Some(y0) = across(scale(joint.ng, -1.0), x0) else {
        return Ok(Err(Miss::NoSeam));
    };
    let frame_at = |s: f64| {
        let motion = joint.path.motion(s);
        (
            joint.path.point(s),
            motion.apply_vector(x0),
            motion.apply_vector(y0),
        )
    };
    // Where the lips are at the side face's level and at the groove's depth:
    // the farthest apart all along the seam.
    let mut mouth = (f64::INFINITY, f64::NEG_INFINITY);
    let mut root = mouth;
    let mut bottom = mouth;
    let slotted = values.slotted();
    for (s, lip) in &seam.lips {
        let frame = frame_at(*s);
        let spans = [
            (&mut mouth, 0.0),
            (&mut root, size),
            // (At the gap's depth, mitcad#8210.)
            (&mut bottom, values.deep.max(size)),
        ];
        for (span, depth) in spans.into_iter().take(if slotted { 3 } else { 2 }) {
            let (Some(near), Some(far)) = (
                part.lip_at(k, &joint.contact, frame, depth),
                other.lip_at(k, lip, frame, depth),
            ) else {
                return Ok(Err(Miss::NoSeam));
            };
            *span = (span.0.min(near.0), span.1.max(far.0));
        }
    }
    let centre = (root.0 + root.1) / 2.0;
    // The root on each side of the centre: to the lip, or to the root gap
    // there, measured from a joint that parts the lips' distance as the two
    // gaps are to each other (mitcad#6702; in the middle for equal ones).
    let apart = ((root.1 - root.0) / 2.0).max(0.0);
    let joint_off = if values.root() > 0.0 {
        apart * (values.gaps[0] - values.gaps[1]) / values.root()
    } else {
        0.0
    };
    let half_root = [
        apart.max(values.gaps[0] - joint_off),
        apart.max(values.gaps[1] + joint_off),
    ];
    // Each side opens by its own bevel angle (mitcad#6571), the first
    // part's first, and covers the lips' mouth.
    let lips = (mouth.1 - centre).max(centre - mouth.0);
    let half_mouth = [0, 1].map(|i| (half_root[i] + size * values.bevels[i].tan()).max(lips));
    if half_mouth.iter().all(|half| *half <= SAME_POINT) {
        return Ok(Err(Miss::NoGap));
    }

    // Both lips as deep as the groove: a point just inside each, that far
    // down along it.
    let (half, lip) = &seam.lips[0];
    let (p, x, y) = frame_at(*half);
    let deep = size - STEP.min(size / 2.0);
    let deeper = slotted.then_some((deep + values.deep - size, Miss::GapTooDeep));
    for (solid, face) in [(part, &joint.contact), (other, lip)] {
        let Some((_, edge, normal)) = solid.lip_at(k, face, (p, x, y), 0.0) else {
            return Ok(Err(Miss::NoSeam));
        };
        let Some(down) = across(y, normal) else {
            return Ok(Err(Miss::NoSeam));
        };
        for (deep, miss) in [(deep, Miss::TooDeep)].into_iter().chain(deeper) {
            let probe = add(edge, sub(scale(down, deep), scale(normal, STEP)));
            if !solid.inside(k, &[probe])?[0] {
                return Ok(Err(miss));
            }
        }
    }

    // Where each flank comes out of its side face, when that is above the
    // joint edge's level (a tube's bore, plates out of line).
    let slopes = [0, 1].map(|i| (half_mouth[i] - half_root[i]) / size);
    let mut level: f64 = 0.0;
    for (i, solid, way) in [(0, part, -1.0), (1, other, 1.0)] {
        let flank = |depth: f64| {
            let off = centre + way * (half_root[i] + (size - depth) * slopes[i]);
            add(p, add(scale(x, off), scale(y, depth)))
        };
        let crossings = solid.crossings(k, flank(size / 2.0), flank(-size))?;
        if let Some((t, false)) = crossings.first() {
            let out = size / 2.0 - t * 1.5 * size;
            // (Higher up it is another feature's wall, not the side face.)
            if out >= -size / 2.0 {
                level = level.min(out);
            }
        }
    }
    if level > -SAME_POINT {
        level = 0.0;
    }
    let top = [0, 1].map(|i| half_root[i] + (size - level) * slopes[i]);
    let mut outline = vec![[centre - top[0], level], [centre + top[1], level]];
    if half_root.iter().all(|half| *half <= SAME_POINT) {
        outline.push([centre, size]);
    } else {
        outline.push([centre + half_root[1], size]);
        outline.push([centre - half_root[0], size]);
    }
    if slotted {
        if outline.len() < 4 {
            return Ok(Err(Miss::NoRoot));
        }
        // The gap goes on along the lips.
        let below = [
            (centre - bottom.0).max(values.gaps[0] - joint_off),
            (bottom.1 - centre).max(values.gaps[1] + joint_off),
        ];
        outline = contour::deepened(outline, [centre - below[0], centre + below[1]], values.deep);
    }
    let frame = SketchFrame {
        origin: joint.path.point(0.0),
        x_axis: x0,
        y_axis: y0,
    };
    contour::capped(k, values, joint, (part, other), frame, (outline, slotted))
}

/// Whether the groove laid along a seam takes metal from a lip: a square
/// groove as wide as the gap only fills it.
pub(super) fn takes_metal<K: Kernel>(
    k: &K,
    joint: &Joint,
    section: &Section,
    (part, other): Pair<'_, K::Shape>,
) -> Result<bool, String> {
    let here = section.moved(&joint.path.motion(joint.path.length() / 2.0));
    let corners = here.prepared();
    let n = corners.len();
    // Each flank from the mouth to the root, moved a little into the groove;
    // with a gap (mitcad#8210) also its sides from the root on.
    let mut flanks = vec![
        (corners[0], corners[n - 1], 1.0),
        (corners[1], corners[2], -1.0),
    ];
    if n > 4 {
        flanks.push((corners[n - 1], corners[n - 2], 1.0));
        flanks.push((corners[2], corners[3], -1.0));
    }
    let mut points = Vec::with_capacity(3 * flanks.len());
    for (mouth, root, inward) in flanks {
        for f in [0.1, 0.5, 0.9] {
            points.push(here.frame.point([
                mouth[0] + (root[0] - mouth[0]) * f + inward * SAME_POINT,
                mouth[1] + (root[1] - mouth[1]) * f,
            ]));
        }
    }
    let any = |inside: Vec<bool>| inside.contains(&true);
    Ok(any(part.inside(k, &points)?) || any(other.inside(k, &points)?))
}

/// The part's named edges with their lengths as the kernel lists them, but
/// for a round face's own seams.
fn named_edges<K: Kernel>(k: &K, part: &Part<K::Shape>) -> Result<Vec<(EdgeName, f64)>, String> {
    Ok(k.edges(&part.shape)
        .map_err(kernel_error)?
        .into_iter()
        .filter_map(|info| {
            let edge = info.name?.parse::<EdgeName>().ok()?;
            let [f0, f1] = edge.faces();
            (f0 != f1).then_some((edge, info.length))
        })
        .collect())
}

/// Whether nothing of the parts stands in front of the joint's side face
/// anywhere along the edge: a tube's outside, not its bore.
fn open_side<K: Kernel>(
    k: &K,
    joint: &Joint,
    (part, other): Pair<'_, K::Shape>,
) -> Result<bool, String> {
    for (s, _) in joint.seam.iter().flat_map(|seam| &seam.lips) {
        let out = joint.path.motion(*s).apply_vector(joint.ng);
        let from = add(joint.path.point(*s), scale(out, STEP));
        for solid in [part, other] {
            let to = add(from, scale(out, solid.reach(k, from)));
            if !solid.crossings(k, from, to)?.is_empty() {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// The seam a groove without picked edges is laid along: the longest there
/// is; of its edges (a seam has one on each side of each lip) the first that
/// takes the groove on an open side, else the first that takes it. Or why it
/// does not take the groove (none: there is no seam). A shorter seam is not
/// taken instead: across a lip's end a groove may be as deep as the part is
/// long.
pub(super) fn found<K: Kernel>(
    k: &K,
    values: &Values,
    pair: Pair<'_, K::Shape>,
) -> Result<Result<Joint, Option<Miss>>, String> {
    let mut edges = named_edges(k, pair.0)?;
    edges.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut longest = 0.0_f64;
    let mut seams: Vec<Joint> = Vec::new();
    for (edge, length) in &edges {
        // (A length of 0 is one the kernel does not tell.)
        if !seams.is_empty() && *length > 0.0 && *length < longest - SAME_POINT {
            break;
        }
        let known = (*length > 0.0).then_some(*length);
        if let Ok(joint) = seam_of(k, values, pair, edge, known, 0.0)? {
            longest = longest.max(joint.path.length());
            seams.push(joint);
        }
    }
    seams.retain(|j| j.path.length() >= longest - SAME_POINT);
    let mut fits: Vec<Joint> = Vec::new();
    let mut why = None;
    for joint in seams {
        let Some(seam) = &joint.seam else {
            continue;
        };
        match groove_section(k, values, &joint, seam, pair)? {
            Ok(_) => fits.push(joint),
            Err(miss) => {
                why.get_or_insert(miss);
            }
        }
    }
    for joint in &fits {
        if open_side(k, joint, pair)? {
            return Ok(Ok(joint.clone()));
        }
    }
    Ok(fits.into_iter().next().ok_or(why))
}

/// The joints across the same seam along the first lip's other edges: the
/// candidates for the seam's other side.
pub(super) fn beside<K: Kernel>(
    k: &K,
    values: &Values,
    pair: Pair<'_, K::Shape>,
    joint: &Joint,
) -> Result<Vec<Joint>, String> {
    let mut out = Vec::new();
    for (edge, length) in named_edges(k, pair.0)? {
        if edge == joint.edge || !edge.faces().contains(&joint.contact) {
            continue;
        }
        let known = (length > 0.0).then_some(length);
        if let Ok(found) = seam_of(k, values, pair, &edge, known, 0.0)? {
            out.push(found);
        }
    }
    Ok(out)
}

/// Whether two joints are one seam's, picked on both of its lips on the same
/// side: one weld.
pub(super) fn one_seam(a: &Joint, b: &Joint) -> bool {
    let (Some(sa), Some(sb)) = (&a.seam, &b.seam) else {
        return false;
    };
    let (la, lb) = (a.path.length(), b.path.length());
    let (pa, _, _, _, ta) = a.at(la / 2.0);
    let (pb, _, _, _, tb) = b.at(lb / 2.0);
    let side = |j: &Joint, l: f64| j.path.motion(l / 2.0).apply_vector(j.ng);
    // Beside each other, not farther along the same lips.
    let apart = sub(pb, pa);
    let along = dot(apart, ta).abs();
    sa.lips[0].1 == b.contact
        && sb.lips[0].1 == a.contact
        && dot(side(a, la), side(b, lb)) > FACING
        && dot(ta, tb).abs() > 0.99
        && along < (la + lb) / 4.0
}
