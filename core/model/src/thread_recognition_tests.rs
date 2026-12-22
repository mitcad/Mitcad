// SPDX-License-Identifier: MIT
//! Recognize Threads on sampled faces (mitcad#5749): helicoids made from a
//! thread's basic profile, about tilted axes, split into a face per turn
//! as STEP files store them; and what is no thread.

use super::*;

/// The axial profile of a 60-degree thread (ISO 68-1's basic profile):
/// the radius at `phase` (0 to 1 of the pitch) and its slope dr/dz: a flat
/// P/8 wide at the major radius, one P/4 wide at the minor radius, the
/// flanks between them.
fn iso_profile(major: f64, pitch: f64, phase: f64) -> (f64, f64) {
    let depth = 0.541266 * pitch;
    let (outer, inner) = (major / 2.0, major / 2.0 - depth);
    let flank = 0.3125;
    let slope = depth / (flank * pitch);
    if phase < 0.125 {
        (outer, 0.0)
    } else if phase < 0.125 + flank {
        (outer - (phase - 0.125) / flank * depth, -slope)
    } else if phase < 0.125 + flank + 0.25 {
        (inner, 0.0)
    } else {
        (
            inner + (phase - 0.125 - flank - 0.25) / flank * depth,
            slope,
        )
    }
}

/// A frame about `axis` (unit) through `origin`.
fn frame(axis: Vec3) -> (Vec3, Vec3) {
    let e1 = perpendicular(axis);
    (e1, cross(axis, e1))
}

/// Samples of a thread's surface: `turns` turns from z = 0 along `axis`
/// through `origin`, advance `h` per radian (lead 2 pi |h|), one face per
/// turn, the normals out of the material (the hole's side for an internal
/// thread). `h` = 0 makes annular grooves of the same profile, `pitch`
/// apart.
fn thread_faces(
    origin: Vec3,
    axis: Vec3,
    major: f64,
    pitch: f64,
    h: f64,
    turns: f64,
    internal: bool,
) -> Vec<FaceSamples> {
    let (e1, e2) = frame(axis);
    let lead = if h == 0.0 { pitch } else { TAU * h.abs() };
    let mut faces = Vec::new();
    let whole = turns.ceil() as usize;
    for turn in 0..whole {
        let mut samples = Vec::new();
        let steps = 72;
        for k in 0..steps {
            let theta = TAU * k as f64 / steps as f64 - PI;
            for j in 0..40 {
                let phase = j as f64 / 40.0;
                let (r, slope) = iso_profile(major, pitch, phase);
                // Along the axis: the profile's place in this turn, the
                // helix's advance at this angle, 0 to a lead whichever
                // hand (a left-hand helix falls as the angle grows).
                let advance = if h < 0.0 {
                    h * (theta - PI)
                } else {
                    h * (theta + PI)
                };
                let z = (turn as f64 + phase) * lead + advance;
                if z > turns * lead {
                    continue;
                }
                let radial = add(scale(e1, theta.cos()), scale(e2, theta.sin()));
                let tangent = add(scale(e1, -theta.sin()), scale(e2, theta.cos()));
                let point = add(add(origin, scale(radial, r)), scale(axis, z));
                // dp/dphase (per mm along the profile) and dp/dtheta.
                let along = add(scale(radial, slope), axis);
                let round = add(scale(tangent, r), scale(axis, h));
                let n = cross(along, round);
                let n = scale(n, 1.0 / norm(n));
                // Internal: out of the material is towards the axis.
                let inward = dot(n, radial) < 0.0;
                let normal = if inward == internal {
                    n
                } else {
                    scale(n, -1.0)
                };
                samples.push(Sample { point, normal });
            }
        }
        faces.push(FaceSamples {
            name: format!("F1:import({turn})"),
            surface: FaceSurface::Other,
            samples,
        });
    }
    faces
}

/// A plain coaxial cylinder's samples: a bore of `diameter` from z0 to z1.
fn cylinder(origin: Vec3, axis: Vec3, diameter: f64, z0: f64, z1: f64, name: &str) -> FaceSamples {
    let (e1, e2) = frame(axis);
    let mut samples = Vec::new();
    for k in 0..36 {
        let theta = TAU * k as f64 / 36.0;
        let radial = add(scale(e1, theta.cos()), scale(e2, theta.sin()));
        for j in 0..=10 {
            let z = z0 + (z1 - z0) * j as f64 / 10.0;
            samples.push(Sample {
                point: add(add(origin, scale(radial, diameter / 2.0)), scale(axis, z)),
                normal: scale(radial, -1.0),
            });
        }
    }
    FaceSamples {
        name: name.to_owned(),
        surface: FaceSurface::Analytic,
        samples,
    }
}

fn tilted() -> Vec3 {
    let a: Vec3 = [0.3, -0.5, 0.8];
    scale(a, 1.0 / norm(a))
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn a_tapped_m6_hole_split_into_turns_is_one_m6x1_thread() {
    let origin = [12.0, -4.0, 7.5];
    let axis = tilted();
    let h = 1.0 / TAU;
    let mut faces = thread_faces(origin, axis, 6.0, 1.0, h, 8.0, true);
    // The drill's plain bore beyond the thread, and a face beside it.
    faces.push(cylinder(origin, axis, 4.917, 8.0, 12.0, "F1:import(20)"));
    let threads = recognize(&faces);
    assert_eq!(threads.len(), 1, "{threads:?}");
    let t = &threads[0];
    assert!(t.internal && t.right_handed, "{t:?}");
    assert_eq!(t.starts, 1);
    assert!(
        close(t.pitch, 1.0, 1e-6) && close(t.lead, 1.0, 1e-6),
        "{t:?}"
    );
    assert!(close(t.major_diameter, 6.0, 1e-6), "{t:?}");
    assert!(close(t.minor_diameter, 6.0 - 2.0 * 0.541266, 1e-6), "{t:?}");
    assert!(close(t.flank_angle.unwrap(), 60.0, 0.5), "{t:?}");
    assert!(
        close(t.length, 8.0, 0.05) && close(t.turns, 8.0, 0.05),
        "{t:?}"
    );
    assert!(close(dot(t.direction, axis).abs(), 1.0, 1e-9));
    // The split faces are one thread; the plain bore beyond it is not.
    assert_eq!(t.faces.len(), 8);
    assert!(!t.faces.contains(&"F1:import(20)".to_owned()));
    assert_eq!(t.status, MatchStatus::Matched, "{:?}", t.sizes);
    let size = t.matched_size().unwrap();
    assert_eq!(size.standard, ThreadStandard::IsoMetric);
    assert_eq!(size.designation, "M6x1");
    assert!(t.problems.is_empty(), "{:?}", t.problems);
}

#[test]
fn an_external_left_hand_m10_thread_is_m10x1_5() {
    let origin = [0.0, 0.0, 0.0];
    let axis = [0.0, 0.0, 1.0];
    let h = -1.5 / TAU;
    let faces = thread_faces(origin, axis, 10.0, 1.5, h, 6.0, false);
    let threads = recognize(&faces);
    assert_eq!(threads.len(), 1, "{threads:?}");
    let t = &threads[0];
    assert!(!t.internal && !t.right_handed, "{t:?}");
    assert!(close(t.pitch, 1.5, 1e-6));
    assert!(close(t.length, 9.0, 0.1), "{t:?}");
    assert_eq!(t.matched_size().unwrap().designation, "M10x1.5");
    assert!(t.problems.is_empty(), "{:?}", t.problems);
}

#[test]
fn a_root_strip_past_the_flanks_end_belongs_to_the_thread() {
    let origin = [1.0, 2.0, 3.0];
    let axis = [0.0, 1.0, 0.0];
    let h = 1.0 / TAU;
    let mut faces = thread_faces(origin, axis, 6.0, 1.0, h, 5.0, true);
    // A strip on the root's cylinder from a little before the flanks' first
    // samples (where the hole meets a cross bore) into the thread.
    faces.push(cylinder(origin, axis, 6.0, -0.06, 0.4, "F1:import(31)"));
    let threads = recognize(&faces);
    assert_eq!(threads.len(), 1);
    assert!(threads[0].faces.contains(&"F1:import(31)".to_owned()));
}

#[test]
fn a_flat_crest_cylinder_inside_the_span_belongs_to_the_thread() {
    let origin = [1.0, 2.0, 3.0];
    let axis = [0.0, 1.0, 0.0];
    let h = 1.0 / TAU;
    let mut faces = thread_faces(origin, axis, 6.0, 1.0, h, 5.0, true);
    // A strip on the crest's cylinder within the span.
    let crest = 6.0 - 2.0 * 0.541266;
    faces.push(cylinder(origin, axis, crest, 1.2, 1.4, "F1:import(30)"));
    let threads = recognize(&faces);
    assert_eq!(threads.len(), 1);
    assert!(threads[0].faces.contains(&"F1:import(30)".to_owned()));
}

#[test]
fn annular_grooves_and_a_plain_bore_are_no_threads() {
    let origin = [0.0, 0.0, 0.0];
    let axis = tilted();
    let mut faces = thread_faces(origin, axis, 6.0, 1.0, 0.0, 6.0, true);
    faces.push(cylinder(origin, axis, 5.0, -10.0, 0.0, "F1:import(40)"));
    assert!(recognize(&faces).is_empty());
    assert!(recognize(&[cylinder(origin, axis, 5.0, 0.0, 10.0, "F1:import(0)")]).is_empty());
}

#[test]
fn less_than_a_turn_is_said_and_not_converted() {
    let faces = thread_faces([0.0; 3], [1.0, 0.0, 0.0], 6.0, 1.0, 1.0 / TAU, 0.6, true);
    let threads = recognize(&faces);
    assert_eq!(threads.len(), 1, "{threads:?}");
    assert!(
        threads[0]
            .problems
            .iter()
            .any(|p| p.contains("less than one full turn")),
        "{:?}",
        threads[0].problems
    );
}

#[test]
fn two_sizes_that_fit_alike_are_ambiguous() {
    // A quarter inch thread of 20 per inch whose flanks were not measured:
    // UNC and BSW fit alike.
    let mut thread = RecognizedThread {
        index: 0,
        faces: Vec::new(),
        internal: false,
        right_handed: true,
        lead: 1.27,
        starts: 1,
        pitch: 1.27,
        major_diameter: 6.35,
        minor_diameter: 6.35 - 2.0 * 0.6134 * 1.27,
        flank_angle: None,
        start: [0.0; 3],
        end: [0.0, 0.0, 10.0],
        direction: [0.0, 0.0, 1.0],
        length: 10.0,
        turns: 10.0 / 1.27,
        status: MatchStatus::Unmatched,
        sizes: Vec::new(),
        problems: Vec::new(),
    };
    match_sizes(&mut thread);
    assert_eq!(thread.status, MatchStatus::Ambiguous, "{:?}", thread.sizes);
    let names: Vec<&str> = thread
        .sizes
        .iter()
        .map(|s| s.designation.as_str())
        .collect();
    assert!(names.contains(&"1/4-20 UNC"), "{names:?}");
    assert!(thread.matched_size().is_none());
    // Measured at 60 degrees, only the unified size fits.
    thread.flank_angle = Some(60.0);
    match_sizes(&mut thread);
    assert_eq!(thread.status, MatchStatus::Matched, "{:?}", thread.sizes);
    assert_eq!(thread.matched_size().unwrap().designation, "1/4-20 UNC");
    // A pitch no size has: none.
    thread.pitch = 1.1;
    thread.lead = 1.1;
    match_sizes(&mut thread);
    assert_eq!(thread.status, MatchStatus::Unmatched);
}
