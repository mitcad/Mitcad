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

/// A planar face's samples: `points` with the one `normal`.
fn plane(points: Vec<Vec3>, normal: Vec3, name: &str) -> FaceSamples {
    FaceSamples {
        name: name.to_owned(),
        surface: FaceSurface::Plane,
        samples: points
            .into_iter()
            .map(|point| Sample { point, normal })
            .collect(),
    }
}

/// M6x1's crest in a tapped hole: its basic minor diameter.
const M6_CREST: f64 = 6.0 - 2.0 * 0.541266;

#[test]
fn a_plain_stretch_shorter_than_a_turn_beside_the_thread_stays_out_of_it() {
    // mitcad#5978: the bore runs on, plain, 0.6 mm past the thread's 8
    // turns; once as a face of its own, once as one face with the last
    // turn's crest.
    let origin = [12.0, -4.0, 7.5];
    let axis = tilted();
    let h = 1.0 / TAU;
    for (from, name) in [(8.0, "F1:import(21)"), (7.6, "F1:import(22)")] {
        let mut faces = thread_faces(origin, axis, 6.0, 1.0, h, 8.0, true);
        faces.push(cylinder(origin, axis, M6_CREST, from, 8.6, name));
        let threads = recognize(&faces);
        assert_eq!(threads.len(), 1, "{threads:?}");
        let t = &threads[0];
        assert!(!t.faces.contains(&name.to_owned()), "{:?}", t.faces);
        assert_eq!(t.faces.len(), 8, "{:?}", t.faces);
        assert!(close(t.length, 8.0, 0.05), "{t:?}");
        // The span's ends on the axis: from the first turn to the last.
        let along = |p: Vec3| dot(sub(p, origin), axis);
        let (low, high) = (
            along(t.start).min(along(t.end)),
            along(t.start).max(along(t.end)),
        );
        assert!(
            close(low, 0.0, 0.05) && close(high, 8.0, 0.05),
            "{low} {high}"
        );
        assert_eq!(t.matched_size().unwrap().designation, "M6x1");
        assert!(t.problems.is_empty(), "{:?}", t.problems);
    }
}

#[test]
fn the_grooves_flat_ends_belong_to_the_thread_and_a_floor_or_a_flat_does_not() {
    // mitcad#5978: a partial thread's grooves end flat inside the bore:
    // the end square to the axis and one through it, between the thread's
    // radii, are its faces. The bore's floor reaches the axis, and a flat
    // cut along the bore lies off the axis: neither is.
    let origin = [1.0, 2.0, 3.0];
    let axis = [0.0, 1.0, 0.0];
    let (e1, e2) = frame(axis);
    let h = 1.0 / TAU;
    let at = |r: f64, theta: f64, z: f64| {
        let radial = add(scale(e1, theta.cos()), scale(e2, theta.sin()));
        add(add(origin, scale(radial, r)), scale(axis, z))
    };
    let mut faces = thread_faces(origin, axis, 6.0, 1.0, h, 8.0, true);
    let radii: Vec<f64> = (0..=6)
        .map(|k| M6_CREST / 2.0 + (3.0 - M6_CREST / 2.0) * f64::from(k) / 6.0)
        .collect();
    let mut square = Vec::new();
    let mut through = Vec::new();
    for &r in &radii {
        for k in 0..=8 {
            square.push(at(r, 0.2 * f64::from(k), 8.0));
            through.push(at(r, 2.5, 7.6 + 0.05 * f64::from(k)));
        }
    }
    // (Out of the material past the end: back along the thread.)
    faces.push(plane(square, scale(axis, -1.0), "F1:import(50)"));
    let tangent = add(scale(e1, -(2.5f64).sin()), scale(e2, (2.5f64).cos()));
    faces.push(plane(through, tangent, "F1:import(51)"));
    let mut floor = Vec::new();
    let mut flat = Vec::new();
    for j in 0..=6 {
        for k in 0..=8 {
            floor.push(at(0.2 + 0.35 * f64::from(j), 0.7 * f64::from(k), 8.0));
            let point = add(
                add(origin, scale(e1, 2.8)),
                add(
                    scale(e2, -0.5 + f64::from(j) / 6.0),
                    scale(axis, 2.0 + 0.125 * f64::from(k)),
                ),
            );
            flat.push(point);
        }
    }
    faces.push(plane(floor, scale(axis, -1.0), "F1:import(52)"));
    faces.push(plane(flat, scale(e1, -1.0), "F1:import(53)"));
    let threads = recognize(&faces);
    assert_eq!(threads.len(), 1, "{threads:?}");
    let t = &threads[0];
    let has = |name: &str| t.faces.contains(&name.to_owned());
    assert!(
        has("F1:import(50)") && has("F1:import(51)"),
        "{:?}",
        t.faces
    );
    assert!(
        !has("F1:import(52)") && !has("F1:import(53)"),
        "{:?}",
        t.faces
    );
    assert!(close(t.length, 8.0, 0.05), "{t:?}");
    assert_eq!(t.matched_size().unwrap().designation, "M6x1");
    assert!(t.problems.is_empty(), "{:?}", t.problems);
}

#[test]
fn a_shafts_groove_ends_face_the_thread_and_its_shoulders_and_slots_do_not() {
    // mitcad#6561: an M10x1.5 shaft threaded over 12 mm. The flat ring at
    // z 12 that faces back along the thread is where its grooves end. A
    // ring there that faces away (the thread's side of a relief groove),
    // and the walls of a slot across the turns, lie between the same radii
    // and are the part's own.
    let origin = [1.0, 2.0, 3.0];
    let axis = tilted();
    let (e1, e2) = frame(axis);
    let lead = 1.5;
    let root = 5.0 - 0.541266 * lead;
    let ring = |z: f64, facing: f64, name: &str| {
        let mut points = Vec::new();
        for k in 0..24 {
            let theta = 0.25 * f64::from(k);
            let radial = add(scale(e1, theta.cos()), scale(e2, theta.sin()));
            for j in 0..=4 {
                let r = root + (5.0 - root) * f64::from(j) / 4.0;
                points.push(add(add(origin, scale(radial, r)), scale(axis, z)));
            }
        }
        plane(points, scale(axis, facing), name)
    };
    let mut faces = thread_faces(origin, axis, 10.0, lead, lead / TAU, 8.0, false);
    faces.push(ring(12.0, -1.0, "F1:import(60)"));
    faces.push(ring(12.0, 1.0, "F1:import(61)"));
    faces.push(ring(5.0, 1.0, "F1:import(62)"));
    faces.push(ring(7.0, -1.0, "F1:import(63)"));
    let threads = recognize(&faces);
    assert_eq!(threads.len(), 1, "{threads:?}");
    let t = &threads[0];
    assert!(!t.internal, "{t:?}");
    let has = |name: &str| t.faces.contains(&name.to_owned());
    assert!(has("F1:import(60)"), "{:?}", t.faces);
    for own in ["F1:import(61)", "F1:import(62)", "F1:import(63)"] {
        assert!(!has(own), "{own}: {:?}", t.faces);
    }
    assert!(close(t.length, 12.0, 0.05), "{t:?}");
    assert_eq!(t.matched_size().unwrap().designation, "M10x1.5");
    assert!(t.problems.is_empty(), "{:?}", t.problems);
}

#[test]
fn the_cone_the_grooves_run_out_along_belongs_to_the_thread_and_a_chamfer_does_not() {
    // mitcad#6561: a shaft's grooves fading out along a cone at the
    // thread's end, which faces back along it; the chamfer at the shaft's
    // tip faces away from the thread. The same in a bore, the cones facing
    // the axis.
    let origin = [-3.0, 0.5, 2.0];
    let axis = tilted();
    let (e1, e2) = frame(axis);
    let lead = 1.5;
    for internal in [false, true] {
        let (crest, root) = if internal {
            (5.0 - 0.541266 * lead, 5.0)
        } else {
            (5.0, 5.0 - 0.541266 * lead)
        };
        // From `r0` at `z0` to `r1` at `z1`, its normal towards the bore's
        // axis or away from the shaft's.
        let side = if internal { -1.0 } else { 1.0 };
        let cone = |(z0, r0): (f64, f64), (z1, r1): (f64, f64), name: &str| {
            let mut samples = Vec::new();
            for k in 0..36 {
                let theta = TAU * f64::from(k) / 36.0;
                let radial = add(scale(e1, theta.cos()), scale(e2, theta.sin()));
                let n = sub(scale(radial, z1 - z0), scale(axis, r1 - r0));
                let n = scale(n, side / norm(n));
                for j in 0..=4 {
                    let t = f64::from(j) / 4.0;
                    let (z, r) = (z0 + (z1 - z0) * t, r0 + (r1 - r0) * t);
                    samples.push(Sample {
                        point: add(add(origin, scale(radial, r)), scale(axis, z)),
                        normal: n,
                    });
                }
            }
            FaceSamples {
                name: name.to_owned(),
                surface: FaceSurface::Analytic,
                samples,
            }
        };
        let mut faces = thread_faces(origin, axis, 10.0, lead, lead / TAU, 8.0, internal);
        faces.push(cone((9.0, root), (12.0, crest), "F1:import(70)"));
        faces.push(cone((0.0, root), (0.8, crest), "F1:import(71)"));
        let threads = recognize(&faces);
        assert_eq!(threads.len(), 1, "{threads:?}");
        let t = &threads[0];
        assert_eq!(t.internal, internal);
        let has = |name: &str| t.faces.contains(&name.to_owned());
        assert!(has("F1:import(70)"), "{:?}", t.faces);
        assert!(!has("F1:import(71)"), "{:?}", t.faces);
        assert!(close(t.length, 12.0, 0.05), "{t:?}");
        assert!(t.problems.is_empty(), "{:?}", t.problems);
    }
}

#[test]
fn a_rods_ends_are_no_groove_ends_of_the_thread_over_its_whole_length() {
    // A rod threaded M10x1.5 over its whole length: each end is a disk
    // whose outline is the thread's section, between the thread's radii.
    // Its inside (sampled by the plane mesh's triangle centres) reaches
    // the axis: the ends stay out of the thread, and converting it leaves
    // the rod its ends.
    let origin = [1.0, 2.0, 3.0];
    let axis = tilted();
    let (e1, e2) = frame(axis);
    let lead = 1.5;
    let turns = 8.0;
    let at = |r: f64, theta: f64, z: f64| {
        let radial = add(scale(e1, theta.cos()), scale(e2, theta.sin()));
        add(add(origin, scale(radial, r)), scale(axis, z))
    };
    let mut faces = thread_faces(origin, axis, 10.0, lead, lead / TAU, turns, false);
    let root = 5.0 - 0.541266 * lead;
    for (z, normal, name) in [
        (0.0, scale(axis, -1.0), "F1:import(90)"),
        (turns * lead, axis, "F1:import(91)"),
    ] {
        let mut points = Vec::new();
        for k in 0..72 {
            let theta = TAU * f64::from(k) / 72.0;
            // The outline, between the root and the crest, and the inside.
            let outline = root + (5.0 - root) * f64::from(k) / 72.0;
            points.push(at(outline, theta, z));
            points.push(at(0.25 + 3.5 * f64::from(k % 8) / 8.0, theta, z));
        }
        faces.push(plane(points, normal, name));
    }
    let threads = recognize(&faces);
    assert_eq!(threads.len(), 1, "{threads:?}");
    let t = &threads[0];
    assert!(!t.internal, "{t:?}");
    assert!(
        !t.faces.contains(&"F1:import(90)".to_owned())
            && !t.faces.contains(&"F1:import(91)".to_owned()),
        "{:?}",
        t.faces
    );
    assert!(close(t.length, turns * lead, 0.05), "{t:?}");
    assert_eq!(t.matched_size().unwrap().designation, "M10x1.5");
}

#[test]
fn a_g_thread_in_a_hole_lists_the_rp_of_its_size_after_it() {
    // ISO 228-1's G 1/2 and ISO 7-1's Rp 1/2 have the same profile and
    // diameters (mitcad#6297): the G stays the match, the Rp can be chosen
    // instead; a shaft has no Rp.
    let pitch = 25.4 / 14.0;
    let mut thread = RecognizedThread {
        index: 0,
        faces: Vec::new(),
        internal: true,
        right_handed: true,
        lead: pitch,
        starts: 1,
        pitch,
        major_diameter: 20.955,
        minor_diameter: 18.6315,
        flank_angle: Some(55.0),
        start: [0.0; 3],
        end: [0.0, 0.0, 15.0],
        direction: [0.0, 0.0, 1.0],
        length: 15.0,
        turns: 15.0 / pitch,
        status: MatchStatus::Unmatched,
        sizes: Vec::new(),
        problems: Vec::new(),
    };
    let names = |thread: &RecognizedThread| -> Vec<String> {
        thread.sizes.iter().map(|s| s.designation.clone()).collect()
    };
    match_sizes(&mut thread);
    assert_eq!(names(&thread), ["G 1/2", "Rp 1/2"]);
    assert_eq!(thread.status, MatchStatus::Matched);
    assert_eq!(thread.matched_size().unwrap().designation, "G 1/2");
    assert_eq!(thread.sizes[1].standard, ThreadStandard::IsoParallel);
    assert_eq!(
        thread.sizes[1].minor_diameter,
        thread.sizes[0].minor_diameter
    );
    thread.internal = false;
    match_sizes(&mut thread);
    assert_eq!(names(&thread), ["G 1/2"]);
}
