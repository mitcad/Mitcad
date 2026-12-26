// SPDX-License-Identifier: MIT
//! Recognize Threads (mitcad#5749): threads modelled as helical grooves in
//! a body (a supplier's STEP part), found, measured and matched against the
//! thread table, so that they can be turned into cosmetic threads
//! (`document/thread_conversion.rs`).
//!
//! Each face is sampled (its mesh's vertices with the surface's normals out
//! of the body). A thread's flanks are helicoids: every surface point moves
//! along the surface under one screw motion, a turn about the axis with an
//! advance of `h` per radian, so each sample's normal is perpendicular to
//! that motion's velocity there. Fitting the screw motion to the normals is
//! one 6x6 least-squares problem (the normals' linear line complex),
//! reduced to a 3x3 eigenproblem for the axis direction; it gives the axis,
//! the lead (2 pi |h|) and the hand at once. A surface of revolution (an
//! annular groove, a fillet) fits with `h` = 0 and is no thread; a plane, a
//! cylinder or a prism has normals in one plane and gives no fit at all.
//!
//! Faces that fit one screw motion (the same axis and lead), close along
//! the axis, are one thread; coaxial cylinders inside its span and its
//! radii (flat crests and roots) belong to it too, and so do the grooves'
//! ends inside the material, between its radii and facing back along it: flat
//! ones (planes square to the axis or through it) and the cones the grooves
//! run out along (mitcad#6561).
//! A face on the crest's cylinder that runs on past the span is the plain
//! bore or shaft beside the thread (mitcad#5978), however short: it stays
//! out, and the span (flanks, roots and ends) does not reach over it.
//! Measured in the axis's frame: the radii (crest and root), the span,
//! which side the material is on (the normals point out of it), the flank
//! angle (the normal's radial over axial part on the flanks), the number
//! of starts (the profile repeats within the lead) and whether the profile
//! tapers. The
//! sizes of the thread table whose pitch, starts, diameters and flank
//! angle fit within tolerances are the thread's matches; none or several
//! close ones is said, never guessed. A hole's `Rp` thread (ISO 7-1) has
//! the profile and diameters of the `G` thread of its size: it is listed
//! after that `G`, which stays the match, to be chosen instead.

use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

use serde::Serialize;

use crate::datum::SurfaceGeometry;
use crate::exchange::MeshTolerance;
use crate::features::thread_table::{self, ThreadData, ThreadStandard};
use crate::kernel::{Kernel, KernelError};
use crate::point_cloud_tools::symmetric_eigen;
use mitcad_vec3::{add, cross, dot, norm, scale, sub};

type Vec3 = [f64; 3];

/// A point of a face with the surface's unit normal out of the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub point: Vec3,
    pub normal: Vec3,
}

/// What a face's surface is, as far as recognition cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceSurface {
    /// Never part of a thread.
    Plane,
    /// A cylinder, cone, sphere or torus: part of a thread only when it
    /// fits a thread found on other faces (a flat crest or root).
    Analytic,
    /// A spline, a swept or another surface: a thread's flank may be one.
    Other,
}

/// A face's name (its first; empty when it has none), surface and samples.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceSamples {
    pub name: String,
    pub surface: FaceSurface,
    pub samples: Vec<Sample>,
}

/// A size of the thread table that fits a recognised thread.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SizeMatch {
    pub standard: ThreadStandard,
    pub designation: String,
    /// The size's basic major diameter D, mm.
    pub major_diameter: f64,
    /// The size's basic minor diameter D1, mm: the bore of a tapped hole.
    pub minor_diameter: f64,
    pub pitch: f64,
    /// How far the measurements are from the size (smaller is closer).
    #[serde(skip)]
    pub score: f64,
}

/// Whether a recognised thread has one size of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchStatus {
    /// One size fits clearly better than any other.
    Matched,
    /// Several sizes fit about as well: one has to be chosen.
    Ambiguous,
    /// No size of the table fits.
    Unmatched,
}

/// A thread found in a body (see the module).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecognizedThread {
    /// Its place in the body's list, which the conversion names.
    pub index: usize,
    /// The faces it is made of (flanks, crests and roots, and the ends of
    /// its grooves inside the material), the body's names; a split face's
    /// pieces each.
    pub faces: Vec<String>,
    /// A hole's thread (the material outside it) or a shaft's.
    pub internal: bool,
    pub right_handed: bool,
    /// The advance per turn, mm.
    pub lead: f64,
    pub starts: u32,
    /// The lead over the starts, mm.
    pub pitch: f64,
    /// The largest and smallest diameters of its faces, mm.
    pub major_diameter: f64,
    pub minor_diameter: f64,
    /// The angle between the flanks, degrees; None when the flanks could
    /// not be measured.
    pub flank_angle: Option<f64>,
    /// Where its span starts and ends on the axis, and the axis's unit
    /// direction from start to end.
    pub start: Vec3,
    pub end: Vec3,
    pub direction: Vec3,
    pub length: f64,
    /// The length over the lead.
    pub turns: f64,
    pub status: MatchStatus,
    /// The sizes that fit, closest first.
    pub sizes: Vec<SizeMatch>,
    /// Why it cannot be turned into a cosmetic thread as it is, in words;
    /// empty when it can (with a size).
    pub problems: Vec<String>,
}

impl RecognizedThread {
    /// The size it is turned into without a choice: the one it matched.
    pub fn matched_size(&self) -> Option<&SizeMatch> {
        match self.status {
            MatchStatus::Matched => self.sizes.first(),
            _ => None,
        }
    }
}

/// The fewest samples a face is fitted with.
const MIN_SAMPLES: usize = 12;
/// How far the normals may be from the screw motion, relative to the
/// radius (B-spline approximations of helicoids in STEP files).
const FIT_TOLERANCE: f64 = 5.0e-3;
/// Bins of the profile over one lead.
const PROFILE_BINS: usize = 96;
/// Bins round the axis for the coverage check.
const AROUND_BINS: usize = 24;

/// A screw motion fitted to samples: the axis through `point` along the
/// unit `axis`, the advance `h` per radian (positive: right-handed), the
/// RMS of the normals' velocity components (mm) and the samples' mean
/// distance from the axis.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Screw {
    point: Vec3,
    axis: Vec3,
    h: f64,
    rms: f64,
    radius: f64,
}

impl Screw {
    fn lead(&self) -> f64 {
        TAU * self.h.abs()
    }

    /// The motion's velocity at `p`.
    fn velocity(&self, p: Vec3) -> Vec3 {
        add(
            cross(self.axis, sub(p, self.point)),
            scale(self.axis, self.h),
        )
    }

    /// Whether the samples fit it within the tolerance.
    fn fits(&self) -> bool {
        self.rms <= FIT_TOLERANCE * self.radius + 1.0e-6
    }

    /// Whether it is a helical motion, not a turn alone (a surface of
    /// revolution), with a lead a thread can have: at least 0.1 mm and 2 %
    /// of the radius, at most the diameter.
    fn helical(&self) -> bool {
        let lead = self.lead();
        lead >= (0.02 * self.radius).max(0.1) && lead <= 2.0 * self.radius
    }

    /// The axial coordinate, the distance from the axis and the radial unit
    /// vector (None on the axis) of `p`.
    fn polar(&self, p: Vec3) -> (f64, f64, Option<Vec3>) {
        let q = sub(p, self.point);
        let z = dot(q, self.axis);
        let radial = sub(q, scale(self.axis, z));
        let r = norm(radial);
        (z, r, (r > 1.0e-12).then(|| scale(radial, 1.0 / r)))
    }
}

/// The screw motion that fits the samples' normals best (see the module),
/// or None when the normals do not determine one (fewer than
/// [`MIN_SAMPLES`], all in one plane: a plane, a cylinder or a prism; or a
/// family of motions fits: a sphere).
fn fit_screw(samples: &[Sample]) -> Option<Screw> {
    if samples.len() < MIN_SAMPLES {
        return None;
    }
    let count = samples.len() as f64;
    let mut centre = [0.0; 3];
    for s in samples {
        centre = add(centre, s.point);
    }
    let centre = scale(centre, 1.0 / count);
    // M = sum of w w^T with w = (q x n, n): A, B and C its blocks.
    let mut a = [[0.0; 3]; 3];
    let mut b = [[0.0; 3]; 3];
    let mut c = [[0.0; 3]; 3];
    for s in samples {
        let q = sub(s.point, centre);
        let m = cross(q, s.normal);
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += m[i] * m[j];
                b[i][j] += m[i] * s.normal[j];
                c[i][j] += s.normal[i] * s.normal[j];
            }
        }
    }
    // C's inverse through its eigenvalues; normals in one plane leave it
    // singular.
    let (values, vectors) = symmetric_eigen(c);
    let spread = values[0] > 1.0e-4 * values[2];
    if !spread {
        return None;
    }
    let mut c_inv = [[0.0; 3]; 3];
    for k in 0..3 {
        for i in 0..3 {
            for j in 0..3 {
                c_inv[i][j] += vectors[i][k] * vectors[j][k] / values[k];
            }
        }
    }
    // R = A - B C^-1 B^T.
    let mut bc = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            bc[i][j] = (0..3).map(|k| b[i][k] * c_inv[k][j]).sum();
        }
    }
    let mut r = a;
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] -= (0..3).map(|k| bc[i][k] * b[j][k]).sum::<f64>();
        }
    }
    let (values, vectors) = symmetric_eigen(r);
    let axis = [vectors[0][0], vectors[1][0], vectors[2][0]];
    let length = norm(axis);
    let unit = length > 0.5;
    if !unit {
        return None;
    }
    let axis = scale(axis, 1.0 / length);
    let smallest = values[0].max(0.0);
    // A family of motions fits (a sphere, a tiny patch): no one axis.
    let scale_sq = (0..3).map(|i| a[i][i]).sum::<f64>().max(1.0e-300);
    if !(values[1] > 100.0 * smallest && values[1] > 1.0e-10 * scale_sq) {
        return None;
    }
    // c' = -C^-1 B^T a: the motion's translation part with the advance.
    let bt_a: Vec3 = std::array::from_fn(|j| (0..3).map(|i| b[i][j] * axis[i]).sum());
    let shift: Vec3 = std::array::from_fn(|i| -(0..3).map(|j| c_inv[i][j] * bt_a[j]).sum::<f64>());
    let h = dot(axis, shift);
    let point = add(centre, cross(axis, shift));
    let mut screw = Screw {
        point,
        axis,
        h,
        rms: (smallest / count).sqrt(),
        radius: 0.0,
    };
    screw.radius = samples.iter().map(|s| screw.polar(s.point).1).sum::<f64>() / count;
    Some(screw)
}

/// Whether two screw motions are one: the same axis line and advance.
fn same_screw(one: &Screw, other: &Screw) -> bool {
    // The advance per radian keeps its sign whichever way a fit's axis
    // points (both flip), so the two compare as they are.
    let parallel = dot(one.axis, other.axis).abs() >= 1.0f64.to_radians().cos();
    let (_, off, _) = one.polar(other.point);
    parallel
        && off <= 0.02 * one.radius + 0.01
        && (one.h - other.h).abs() <= 0.01 * one.h.abs() + 1.0e-4
}

/// Union-find's root.
fn root(parents: &mut [usize], mut i: usize) -> usize {
    while parents[i] != i {
        parents[i] = parents[parents[i]];
        i = parents[i];
    }
    i
}

/// The threads in the faces (see the module), in the order of their first
/// faces.
pub fn recognize(faces: &[FaceSamples]) -> Vec<RecognizedThread> {
    // Each face that may be a flank, fitted alone.
    let fits: Vec<Option<Screw>> = faces
        .iter()
        .map(|face| match face.surface {
            FaceSurface::Other => fit_screw(&face.samples).filter(|s| s.fits() && s.helical()),
            _ => None,
        })
        .collect();
    let helical: Vec<usize> = (0..faces.len()).filter(|&i| fits[i].is_some()).collect();
    let mut parents: Vec<usize> = (0..faces.len()).collect();
    for (k, &i) in helical.iter().enumerate() {
        for &j in &helical[k + 1..] {
            let (Some(one), Some(other)) = (&fits[i], &fits[j]) else {
                continue;
            };
            if same_screw(one, other) {
                let (ri, rj) = (root(&mut parents, i), root(&mut parents, j));
                parents[rj] = ri;
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &i in &helical {
        let r = root(&mut parents, i);
        groups.entry(r).or_default().push(i);
    }
    let mut taken = vec![false; faces.len()];
    for &i in &helical {
        taken[i] = true;
    }
    let mut threads = Vec::new();
    let mut groups: Vec<Vec<usize>> = groups.into_values().collect();
    groups.sort_by_key(|g| g.iter().copied().min().unwrap_or(0));
    for group in groups {
        for part in split_along_axis(faces, &fits, group) {
            if let Some(thread) = measure(faces, &part, &mut taken) {
                threads.push(thread);
            }
        }
    }
    threads.sort_by_key(|t| {
        t.faces
            .first()
            .and_then(|f| faces.iter().position(|face| &face.name == f))
            .unwrap_or(usize::MAX)
    });
    for (index, thread) in threads.iter_mut().enumerate() {
        thread.index = index;
    }
    threads
}

/// A group of faces on one screw motion split where its faces leave a gap
/// of more than a lead along the axis (two threaded parts of one stud).
fn split_along_axis(
    faces: &[FaceSamples],
    fits: &[Option<Screw>],
    group: Vec<usize>,
) -> Vec<Vec<usize>> {
    let Some(screw) = group.first().and_then(|&i| fits[i]) else {
        return Vec::new();
    };
    let lead = screw.lead();
    let mut ranges: Vec<(f64, f64, usize)> = group
        .iter()
        .map(|&i| {
            let (low, high) = faces[i]
                .samples
                .iter()
                .map(|s| screw.polar(s.point).0)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), z| {
                    (l.min(z), h.max(z))
                });
            (low, high, i)
        })
        .collect();
    ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut parts: Vec<Vec<usize>> = Vec::new();
    let mut reach = f64::NEG_INFINITY;
    for (low, high, i) in ranges {
        match parts.last_mut() {
            Some(part) if low <= reach + lead => part.push(i),
            _ => parts.push(vec![i]),
        }
        reach = reach.max(high);
    }
    for part in &mut parts {
        part.sort_unstable();
    }
    parts
}

/// What a thread's samples measure in its axis's frame.
struct Measured {
    internal: bool,
    r_min: f64,
    r_max: f64,
    flank_half_angle: Option<f64>,
    starts: u32,
    taper: f64,
    around: bool,
    outward: f64,
}

/// The thread on the faces of `group` (one screw motion), with the coaxial
/// cylinders inside it added (taken: faces already in a thread); None when
/// they are no thread (a coil, a twisted flute).
fn measure(faces: &[FaceSamples], group: &[usize], taken: &mut [bool]) -> Option<RecognizedThread> {
    let pooled: Vec<Sample> = group
        .iter()
        .flat_map(|&i| faces[i].samples.iter().copied())
        .collect();
    let screw = fit_screw(&pooled)?;
    if !screw.helical() {
        return None;
    }
    let mut problems = Vec::new();
    if !screw.fits() {
        problems.push("its faces do not lie on one helix".to_owned());
    }
    let span = |samples: &[Sample]| {
        samples.iter().fold(
            (
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ),
            |(zl, zh, rl, rh), s| {
                let (z, r, _) = screw.polar(s.point);
                (zl.min(z), zh.max(z), rl.min(r), rh.max(r))
            },
        )
    };
    let (z_low, z_high, r_low, r_high) = span(&pooled);
    // The crest's radius, where the plain face of the bore or shaft lies:
    // the flanks' normals point out of the material, towards the axis in a
    // hole (the crests at the smallest radius), away from it on a shaft.
    let flanks_outward: f64 = pooled
        .iter()
        .filter_map(|s| screw.polar(s.point).2.map(|radial| dot(s.normal, radial)))
        .sum();
    let crest = if flanks_outward < 0.0 { r_low } else { r_high };
    // Flat crests and roots: coaxial cylinders (and faces the screw motion
    // carries along themselves) within the radii that overlap the span. At
    // the thread's ends they may run on past the flanks' samples (a root
    // strip to where the hole meets a cross bore or the outside, beyond the
    // flanks' last sampled points), but by less than a turn; a plain stretch
    // of the bore or shaft beyond the thread runs on further and is no part
    // of it. The grooves' ends inside the bore or on the shaft between the
    // radii belong to it too: flat ones (planes square to the axis, or
    // through it) and the cones the grooves run out along.
    let lead = screw.lead();
    let z_tol = 0.02 * lead + 1.0e-3;
    let r_tol = 0.02 * (r_high - r_low) + 1.0e-3;
    let mut members: Vec<usize> = group.to_vec();
    // Faces of the thread that are no part of its profile (the grooves'
    // ends), and the faces on the crest's cylinder, which belong to it
    // only within its own span.
    let mut ends = Vec::new();
    let mut on_crest = Vec::new();
    for (i, face) in faces.iter().enumerate() {
        if taken[i] || face.samples.is_empty() {
            continue;
        }
        let polar: Vec<(f64, f64)> = face
            .samples
            .iter()
            .map(|s| {
                let (z, r, _) = screw.polar(s.point);
                (z, r)
            })
            .collect();
        let within = polar.iter().all(|&(z, r)| {
            z >= z_low - lead - z_tol
                && z <= z_high + lead + z_tol
                && r >= r_low - r_tol
                && r <= r_high + r_tol
        });
        let overlaps = polar
            .iter()
            .any(|&(z, _)| z >= z_low - z_tol && z <= z_high + z_tol);
        if !within || !overlaps {
            continue;
        }
        if face.surface == FaceSurface::Plane {
            if groove_end(&screw, &face.samples, (z_low, z_high)) {
                ends.push(i);
            }
            continue;
        }
        if face.surface == FaceSurface::Analytic
            && groove_run_out(&screw, &face.samples, (z_low, z_high), flanks_outward < 0.0)
        {
            ends.push(i);
            continue;
        }
        let carried = face.samples.iter().all(|s| {
            let v = screw.velocity(s.point);
            dot(v, s.normal).abs() <= FIT_TOLERANCE * norm(v).max(screw.radius) + 1.0e-6
        });
        if !carried {
            continue;
        }
        if polar.iter().all(|&(_, r)| (r - crest).abs() <= r_tol) {
            on_crest.push(i);
        } else {
            members.push(i);
        }
    }
    // The thread's own span: its flanks, roots and the grooves' ends. A
    // face on the crest's cylinder that runs on past it, by any length, is
    // the plain bore or shaft beside the thread (mitcad#5978): it stays as
    // it is, and the span does not reach over it.
    let (span_low, span_high) = members
        .iter()
        .chain(&ends)
        .flat_map(|&i| faces[i].samples.iter())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), s| {
            let z = screw.polar(s.point).0;
            (low.min(z), high.max(z))
        });
    for i in on_crest {
        let inside = faces[i].samples.iter().all(|s| {
            let z = screw.polar(s.point).0;
            z >= span_low - z_tol && z <= span_high + z_tol
        });
        if inside {
            members.push(i);
        }
    }
    members.sort_unstable();
    let samples: Vec<Sample> = members
        .iter()
        .flat_map(|&i| faces[i].samples.iter().copied())
        .collect();
    let measured = measure_profile(&screw, &samples);
    // A coil or a tube along a helix has normals out of it all round: no
    // side the material is on.
    if measured.outward.abs() < 0.3 {
        return None;
    }
    members.extend(ends);
    members.sort_unstable();
    for &i in &members {
        taken[i] = true;
    }
    let starts = measured.starts;
    let pitch = lead / f64::from(starts);
    let depth = measured.r_max - measured.r_min;
    if !(depth >= 0.25 * pitch && depth <= 1.0 * pitch) {
        problems
            .push("its grooves are too shallow or too deep for a thread of its pitch".to_owned());
    }
    let length = span_high - span_low;
    if length < lead {
        problems.push("less than one full turn of it is modeled".to_owned());
    }
    if !measured.around {
        problems.push("it does not run all the way round its axis".to_owned());
    }
    if measured.taper.abs() > 0.01 {
        problems.push("it tapers along its axis".to_owned());
    }
    if measured.flank_half_angle.is_none() {
        problems.push("its flanks could not be measured".to_owned());
    }
    let names: Vec<String> = members.iter().map(|&i| faces[i].name.clone()).collect();
    if names.iter().any(String::is_empty) {
        problems.push("a face of it has no name".to_owned());
    }
    let direction = screw.axis;
    let start = add(screw.point, scale(direction, span_low));
    let end = add(screw.point, scale(direction, span_high));
    let mut thread = RecognizedThread {
        index: 0,
        faces: names,
        internal: measured.internal,
        // The motion's turn about `axis` with an advance along it: a
        // positive advance is a right-hand thread, whichever way the axis
        // points.
        right_handed: screw.h > 0.0,
        lead,
        starts,
        pitch,
        major_diameter: 2.0 * measured.r_max,
        minor_diameter: 2.0 * measured.r_min,
        flank_angle: measured.flank_half_angle.map(|a| 2.0 * a),
        start,
        end,
        direction,
        length,
        turns: length / lead,
        status: MatchStatus::Unmatched,
        sizes: Vec::new(),
        problems,
    };
    match_sizes(&mut thread);
    Some(thread)
}

/// Whether a planar face is where grooves end flat (a partial thread's
/// end inside the bore or on the shaft, mitcad#5978): a plane square to
/// the screw's axis, or one through the axis. (Its place between the
/// thread's radii is checked by the caller.) The square one lies where the
/// flanks end (`span`, along the axis) and faces back along the thread, the
/// one through the axis within a turn of an end (mitcad#6561): a shoulder
/// facing away from the thread (a relief groove's side, a shaft's end) and
/// the walls of a slot across the turns are the part's own. A flat cut
/// along a shaft or into a bore lies off the axis, and is no groove's end.
fn groove_end(screw: &Screw, samples: &[Sample], span: (f64, f64)) -> bool {
    let tilt = 1.0f64.to_radians();
    let (low, high) = span;
    let lead = screw.lead();
    let near = 0.1 * lead + 1.0e-3;
    let square = |end: f64, facing: f64| {
        samples.iter().all(|s| {
            facing * dot(s.normal, screw.axis) >= tilt.cos()
                && (screw.polar(s.point).0 - end).abs() <= near
        })
    };
    let at_an_end = samples
        .iter()
        .all(|s| screw.polar(s.point).0 <= low + lead + near)
        || samples
            .iter()
            .all(|s| screw.polar(s.point).0 >= high - lead - near);
    let through = samples.iter().all(|s| {
        dot(s.normal, screw.axis).abs() <= tilt.sin()
            && screw
                .polar(s.point)
                .2
                .is_some_and(|radial| dot(s.normal, radial).abs() <= tilt.sin())
    });
    square(low, 1.0) || square(high, -1.0) || (at_an_end && through)
}

/// Whether a face is where the grooves run out along a cone (a partial
/// thread's end that fades out of the shaft or the bore, mitcad#6561): a
/// face of revolution about the screw's axis beside the flanks (within
/// `span`, along the axis) that faces the grooves' open side and back along
/// the thread. (Its place between the thread's radii is checked by the
/// caller.) A chamfer or a countersink at the thread's start faces away
/// from the thread, and a coaxial cylinder faces neither way along it.
fn groove_run_out(screw: &Screw, samples: &[Sample], span: (f64, f64), internal: bool) -> bool {
    let tilt = 1.0f64.to_radians().sin();
    let near = 0.1 * screw.lead() + 1.0e-3;
    let (low, high) = span;
    let middle = (low + high) / 2.0;
    samples.iter().all(|s| {
        let (z, _, radial) = screw.polar(s.point);
        let Some(radial) = radial else {
            return false;
        };
        let along = dot(s.normal, screw.axis);
        let out = dot(s.normal, radial);
        let round = dot(s.normal, cross(screw.axis, radial));
        let open = if internal { out < 0.0 } else { out > 0.0 };
        let back = if z < middle { along } else { -along };
        round.abs() <= tilt && open && back >= tilt && z >= low - near && z <= high + near
    })
}

/// The thread's sizes of the table and whether one of them is its size:
/// none fits, one fits clearly better than the others (by a score of 1:
/// a pitch's worth of diameter), or several fit about as well.
fn match_sizes(thread: &mut RecognizedThread) {
    let half_angle = thread.flank_angle.map(|a| a / 2.0);
    thread.sizes = table_matches(thread, half_angle);
    thread.status = match thread.sizes.as_slice() {
        [] => MatchStatus::Unmatched,
        [_] => MatchStatus::Matched,
        [best, second, ..] if second.score >= best.score + 1.0 => MatchStatus::Matched,
        _ => MatchStatus::Ambiguous,
    };
    if thread.internal {
        offer_parallel_pipe(&mut thread.sizes);
    }
}

/// Lists after each `G` size the `Rp` of the same size (mitcad#6297): no
/// measurement tells ISO 228-1's internal thread from ISO 7-1's parallel
/// one, so neither makes the other uncertain.
fn offer_parallel_pipe(sizes: &mut Vec<SizeMatch>) {
    let standard = ThreadStandard::IsoParallel;
    let mut listed = Vec::with_capacity(sizes.len());
    for size in sizes.drain(..) {
        let parallel = size
            .designation
            .strip_prefix("G ")
            .and_then(|g| thread_table::lookup(standard, &format!("Rp {g}")).ok())
            .map(|data| SizeMatch {
                standard,
                designation: data.designation,
                major_diameter: data.major,
                minor_diameter: data.minor,
                pitch: data.pitch,
                score: size.score,
            });
        listed.push(size);
        listed.extend(parallel);
    }
    *sizes = listed;
}

/// The radii, side, flank angle, starts, taper and coverage of a
/// thread's samples about the screw motion's axis.
fn measure_profile(screw: &Screw, samples: &[Sample]) -> Measured {
    let lead = screw.lead();
    let e1 = perpendicular(screw.axis);
    let e2 = cross(screw.axis, e1);
    let mut r_min = f64::INFINITY;
    let mut r_max = f64::NEG_INFINITY;
    let mut outward = 0.0;
    let mut halves = Vec::new();
    let mut bins: Vec<Vec<(f64, f64)>> = vec![Vec::new(); PROFILE_BINS];
    let mut around = [false; AROUND_BINS];
    for s in samples {
        let (z, r, radial) = screw.polar(s.point);
        r_min = r_min.min(r);
        r_max = r_max.max(r);
        let Some(radial) = radial else {
            continue;
        };
        let n_r = dot(s.normal, radial);
        let n_a = dot(s.normal, screw.axis);
        outward += n_r;
        // The flank's angle to the radial plane (the axial section's
        // slope, whatever the helix's lead).
        let half = n_r.abs().atan2(n_a.abs()).to_degrees();
        if (2.0..=50.0).contains(&half) {
            halves.push(half);
        }
        let q = sub(s.point, screw.point);
        let theta = dot(q, e2).atan2(dot(q, e1));
        let phase = (z - screw.h * theta).rem_euclid(lead) / lead;
        let bin = ((phase * PROFILE_BINS as f64) as usize).min(PROFILE_BINS - 1);
        bins[bin].push((z, r));
        let slot = (((theta + PI) / TAU * AROUND_BINS as f64) as usize).min(AROUND_BINS - 1);
        around[slot] = true;
    }
    let count = samples.len().max(1) as f64;
    let outward = outward / count;
    halves.sort_by(f64::total_cmp);
    let flank_half_angle = (halves.len() >= 10).then(|| halves[halves.len() / 2]);
    // The profile's mean radius per bin; it repeats every lead / starts.
    let means: Vec<Option<f64>> = bins
        .iter()
        .map(|b| (!b.is_empty()).then(|| b.iter().map(|(_, r)| r).sum::<f64>() / b.len() as f64))
        .collect();
    let filled = means.iter().filter(|m| m.is_some()).count();
    let depth = (r_max - r_min).max(1.0e-9);
    let mut starts = 1;
    if filled * 10 >= PROFILE_BINS * 6 {
        for n in [4usize, 3, 2] {
            let shift = PROFILE_BINS / n;
            let pairs: Vec<f64> = (0..PROFILE_BINS)
                .filter_map(|i| Some((means[i]? - means[(i + shift) % PROFILE_BINS]?).abs()))
                .collect();
            if pairs.len() * 2 >= PROFILE_BINS
                && pairs.iter().sum::<f64>() / pairs.len() as f64 <= 0.1 * depth
            {
                starts = n as u32;
                break;
            }
        }
    }
    // A straight thread's radius is its profile's at each phase wherever
    // along the axis; a tapering one's grows along it.
    let mut zz = 0.0;
    let mut zr = 0.0;
    let mut z_sum = 0.0;
    let mut points = 0.0;
    for (bin, mean) in bins.iter().zip(&means) {
        let Some(mean) = mean else {
            continue;
        };
        for (z, r) in bin {
            z_sum += z;
            points += 1.0;
            zr += z * (r - mean);
        }
    }
    let z_mean = if points > 0.0 { z_sum / points } else { 0.0 };
    for (bin, mean) in bins.iter().zip(&means) {
        if mean.is_some() {
            for (z, _) in bin {
                zz += (z - z_mean) * (z - z_mean);
            }
        }
    }
    let taper = if zz > 1.0e-12 { zr / zz } else { 0.0 };
    Measured {
        internal: outward < 0.0,
        r_min,
        r_max,
        flank_half_angle,
        starts,
        taper,
        around: around.iter().all(|&a| a),
        outward,
    }
}

/// A unit vector at right angles to the unit vector `v`.
fn perpendicular(v: Vec3) -> Vec3 {
    let other = if v[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let p = cross(v, other);
    scale(p, 1.0 / norm(p))
}

/// The straight standards a modelled thread is matched against (no taper
/// pipe threads, which taper; no `Rp`, listed beside its `G`
/// ([`offer_parallel_pipe`]); no forming screws, which have no internal
/// thread; no custom sizes).
const STANDARDS: [ThreadStandard; 5] = [
    ThreadStandard::IsoMetric,
    ThreadStandard::Unified,
    ThreadStandard::Whitworth,
    ThreadStandard::Trapezoidal,
    ThreadStandard::TyreValve,
];

/// The sizes of the table that fit the measured thread, closest first:
/// the same starts, the pitch within 1 %, the diameters within what
/// tolerance classes and modelling allow, and the flank angle within 2
/// degrees.
fn table_matches(thread: &RecognizedThread, half_angle: Option<f64>) -> Vec<SizeMatch> {
    let mut found = Vec::new();
    for standard in STANDARDS {
        for entry in thread_table::sizes(standard) {
            if (entry.major - thread.major_diameter).abs() > 0.5 * thread.pitch + 1.0 {
                continue;
            }
            for designation in &entry.designations {
                let Ok(data) = thread_table::lookup(standard, designation) else {
                    continue;
                };
                if let Some(score) = fit_score(thread, half_angle, &data) {
                    found.push(SizeMatch {
                        standard,
                        designation: data.designation.clone(),
                        major_diameter: data.major,
                        minor_diameter: data.minor,
                        pitch: data.pitch,
                        score,
                    });
                }
            }
        }
    }
    found.sort_by(|a, b| a.score.total_cmp(&b.score));
    found.dedup_by(|a, b| a.standard == b.standard && a.designation == b.designation);
    found
}

/// How far the thread is from a size (see [`table_matches`]); None when it
/// does not fit.
fn fit_score(thread: &RecognizedThread, half_angle: Option<f64>, data: &ThreadData) -> Option<f64> {
    if data.taper.is_some() || data.starts != thread.starts {
        return None;
    }
    let p = data.pitch;
    if (thread.pitch - p).abs() > 0.01 * p + 0.003 {
        return None;
    }
    let within = |value: f64, low: f64, high: f64| value >= low && value <= high;
    let slack = 0.05;
    let (major, minor) = (thread.major_diameter, thread.minor_diameter);
    let fits = if thread.internal {
        // The root at the major diameter or a little past it; the crests
        // at the tap drill, the minor diameter or a little more.
        within(
            major,
            data.major - 0.05 * p - slack,
            data.major + 0.3 * p + slack,
        ) && within(
            minor,
            data.minor - 0.1 * p - slack,
            data.minor + 0.4 * p + slack,
        )
    } else {
        // The crests at the major diameter or a little under it; the root
        // below the minor diameter by the rounding the size allows.
        within(
            major,
            data.major - 0.3 * p - slack,
            data.major + 0.05 * p + slack,
        ) && within(
            minor,
            data.minor - 0.45 * p - slack,
            data.minor + 0.15 * p + slack,
        )
    };
    if !fits {
        return None;
    }
    let angle = data.flank_angle().to_degrees();
    let angle_off = match half_angle {
        Some(measured) => {
            let off = (measured - angle).abs();
            if off > 2.0 {
                return None;
            }
            off
        }
        None => 0.0,
    };
    Some((major - data.major).abs() / p + 20.0 * (thread.pitch - p).abs() / p + angle_off / 4.0)
}

/// The mesh the faces are sampled with: fine enough for a small thread's
/// flanks.
fn sampling() -> MeshTolerance {
    MeshTolerance {
        deviation: 0.01,
        angle: 0.1,
        face_triangles: 0,
        max_edge: 0.0,
    }
}

/// Each face of the shape sampled (its mesh's vertices), with its first
/// name and its surface, in the order of [`Kernel::faces`].
pub fn face_samples<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
) -> Result<Vec<FaceSamples>, KernelError> {
    let geometries = kernel.face_geometries(shape)?;
    let meshes = kernel.face_meshes(shape, &sampling())?;
    let mut faces = Vec::with_capacity(geometries.len());
    let mut next = 0usize;
    for (index, (names, surface)) in geometries.into_iter().enumerate() {
        let count = meshes.face_triangles.get(index).copied().unwrap_or(0) as usize;
        let surface = match surface {
            SurfaceGeometry::Plane { .. } => FaceSurface::Plane,
            SurfaceGeometry::Other { .. } => FaceSurface::Other,
            _ => FaceSurface::Analytic,
        };
        let valid = |v: usize| v < meshes.vertices.len() && v < meshes.normals.len();
        let triangles = &meshes.triangles[next.min(meshes.triangles.len())..]
            [..count.min(meshes.triangles.len().saturating_sub(next))];
        next += count;
        let mut seen = std::collections::BTreeSet::new();
        for triangle in triangles {
            seen.extend(triangle.iter().map(|&v| v as usize));
        }
        let mut samples: Vec<Sample> = seen
            .into_iter()
            .filter(|&v| valid(v))
            .map(|v| Sample {
                point: meshes.vertices[v],
                normal: meshes.normals[v],
            })
            .collect();
        // A plane is meshed with the vertices of its outline only: a disk
        // whose outline is a thread's section (a rod's end, a blind hole's
        // floor) would look like a groove's flat end between the thread's
        // radii. Its triangles' centres sample the inside too (on the plane
        // itself, unlike a curved face's chords).
        if surface == FaceSurface::Plane {
            for triangle in triangles {
                let [a, b, c] = triangle.map(|v| v as usize);
                if !(valid(a) && valid(b) && valid(c)) {
                    continue;
                }
                let point = scale(
                    add(
                        add(meshes.vertices[a], meshes.vertices[b]),
                        meshes.vertices[c],
                    ),
                    1.0 / 3.0,
                );
                let sum = add(add(meshes.normals[a], meshes.normals[b]), meshes.normals[c]);
                let length = norm(sum);
                if length > 0.0 {
                    samples.push(Sample {
                        point,
                        normal: scale(sum, 1.0 / length),
                    });
                }
            }
        }
        samples.retain(|s| (norm(s.normal) - 1.0).abs() < 1.0e-3);
        faces.push(FaceSamples {
            name: names.into_iter().next().unwrap_or_default(),
            surface,
            samples,
        });
    }
    Ok(faces)
}

/// The threads modelled in a body's shape (see the module).
pub fn recognize_threads<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
) -> Result<Vec<RecognizedThread>, KernelError> {
    Ok(recognize(&face_samples(kernel, shape)?))
}

#[cfg(test)]
#[path = "thread_recognition_tests.rs"]
mod tests;
