// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn a_bt40_er32_holder_is_its_nut_a_cone_and_the_flange() {
    let h = make_holder("BT40", "ER32", 70.0).unwrap();
    assert_eq!(h.name, "BT40-ER32-70");
    assert_eq!(h.kind, HolderKind::ColletChuck);
    assert_eq!(h.grips, [2.0, 20.0]);
    // Nut Ø50 up to the 45° cone, which meets the Ø63 flange 27 mm below
    // the gauge line.
    assert_eq!(
        h.profile,
        vec![
            [0.0, 0.0],
            [25.0, 0.0],
            [25.0, 36.5],
            [31.5, 43.0],
            [31.5, 70.0],
            [0.0, 70.0]
        ]
    );
    assert_eq!(h.radius(), 31.5);
}

#[test]
fn every_outline_starts_and_ends_on_the_axis_and_never_goes_down() {
    for h in standard_holders() {
        let p = &h.profile;
        assert_eq!(p.first(), Some(&[0.0, 0.0]), "{}", h.name);
        assert_eq!(p.last(), Some(&[0.0, h.gauge_length]), "{}", h.name);
        assert!(
            p.windows(2).all(|w| w[1][1] >= w[0][1] - 1e-9),
            "{}: {p:?}",
            h.name
        );
        // Never narrower than the nut anywhere below the flange.
        let s = SYSTEMS.iter().find(|s| s.name == h.system).unwrap();
        assert!(h.radius() >= s.nose_diameter / 2.0 - 1e-9, "{}", h.name);
    }
}

#[test]
fn the_standard_list_has_the_shops_holders_once_each_by_taper() {
    let list = standard_holders();
    let names: Vec<&str> = list.iter().map(|h| h.name.as_str()).collect();
    for wanted in [
        "BT40-ER16-70",
        "BT40-ER25-70",
        "BT40-ER32-70",
        "BT40-ER40-70",
        "BT40-DC16-82",
        "BT40-APU13-110",
        "BT50-ER40-100",
        "BT50-APU16-140",
        "BT30-ER20-60",
        "TTS-ER20-52",
    ] {
        assert!(names.contains(&wanted), "{wanted} in {names:?}");
    }
    let mut unique = names.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), names.len());
    assert!(names[0].starts_with("BT30") && names.last().unwrap().starts_with("TTS"));
}

#[test]
fn a_nut_wider_than_the_flange_steps_in_at_the_flange() {
    let h = make_holder("BT30", "ER32", 60.0).unwrap();
    assert_eq!(
        h.profile,
        vec![
            [0.0, 0.0],
            [25.0, 0.0],
            [25.0, 38.0],
            [23.0, 38.0],
            [23.0, 60.0],
            [0.0, 60.0]
        ]
    );
}

#[test]
fn the_shops_dc16_is_32_mm_straight_up_to_the_flange() {
    let h = make_holder("BT40", "DC16", 82.0).unwrap();
    assert_eq!(
        h.profile,
        vec![
            [0.0, 0.0],
            [16.0, 0.0],
            [16.0, 55.0],
            [31.5, 55.0],
            [31.5, 82.0],
            [0.0, 82.0]
        ]
    );
    assert_eq!(
        library_holder("BT40 DC16").unwrap().unwrap().name,
        "BT40-DC16-82"
    );
    assert!(make_holder("BT40", "DC16", 81.0).is_err());
}

#[test]
fn a_tts_holder_is_as_wide_as_its_nut_all_the_way() {
    let h = make_holder("TTS", "ER20", 52.0).unwrap();
    assert_eq!(
        h.profile,
        vec![[0.0, 0.0], [17.5, 0.0], [17.5, 52.0], [0.0, 52.0]]
    );
}

#[test]
fn names_are_read_in_any_spelling_and_other_names_are_not_library_holders() {
    let read = |n: &str| library_holder(n).unwrap().unwrap().name;
    assert_eq!(read("BT40-ER32-70"), "BT40-ER32-70");
    assert_eq!(read("bt40 er32 70mm"), "BT40-ER32-70");
    assert_eq!(read("BT 40 ER 32 85"), "BT40-ER32-85");
    // No gauge length: the common one, else the shortest rounded up.
    assert_eq!(read("BT50 ER40"), "BT50-ER40-100");
    assert_eq!(read("BT30-ER11"), "BT30-ER11-60");
}

#[test]
fn names_in_other_words_are_not_library_holders() {
    for free in [
        "",
        "ER32",
        "BT40",
        "BT40 shell mill arbor",
        "Shrink fit",
        "CAT40-ER32-70",
        "BT40-ER32-70 Haimer",
        "BT40-ER32-long",
    ] {
        assert!(library_holder(free).is_none(), "{free}");
    }
}

#[test]
fn a_library_name_the_library_cannot_make_is_refused_in_words() {
    let refused = |n: &str| library_holder(n).unwrap().unwrap_err();
    assert_eq!(
        refused("BT30-ER50-100"),
        "The holder library has no ER50 on BT30: it has ER11, ER16, ER20, ER25, ER32, APU13."
    );
    assert_eq!(
        refused("BT40-ER32-50"),
        "A BT40 ER32 holder needs a gauge length of 63.5 to 400 mm."
    );
    // No gauge length on a taper the system is not on: still the system's
    // refusal.
    assert!(refused("TTS ER40").starts_with("The holder library has no ER40 on TTS"));
}

#[test]
fn a_shank_outside_the_collet_range_is_said() {
    let h = make_holder("BT40", "ER32", 70.0).unwrap();
    assert_eq!(h.fit(12.0), None);
    assert_eq!(h.fit(20.0), None);
    assert_eq!(
        h.fit(25.0).as_deref(),
        Some("BT40-ER32-70 grips shanks of 2 to 20 mm, not 25 mm.")
    );
}

/// A closed mesh of a profile `[r, z]` (from the axis to the axis, z going
/// up) turned about Z with `n` steps round, its first vertex on +X; moved
/// by `shift` in X.
fn turned_mesh(profile: &[[f64; 2]], n: usize, shift: f64) -> (Vec<P3>, Vec<[u32; 3]>) {
    let mut vertices = Vec::new();
    for p in profile {
        for i in 0..n {
            let a = std::f64::consts::TAU * i as f64 / n as f64;
            vertices.push([shift + p[0] * a.cos(), p[0] * a.sin(), p[1]]);
        }
    }
    let mut triangles = Vec::new();
    for k in 0..profile.len() - 1 {
        for i in 0..n {
            let a = (k * n + i) as u32;
            let b = (k * n + (i + 1) % n) as u32;
            let c = ((k + 1) * n + (i + 1) % n) as u32;
            let d = ((k + 1) * n + i) as u32;
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
    }
    (vertices, triangles)
}

fn assert_close(a: &[[f64; 2]], b: &[[f64; 2]]) {
    assert_eq!(a.len(), b.len(), "{a:?} vs {b:?}");
    for (p, q) in a.iter().zip(b) {
        assert!(
            (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9,
            "{a:?} vs {b:?}"
        );
    }
}

/// A shrink-fit holder as modelled: a Ø20 nose 40 long, a Ø63 flange 20
/// long up to the gauge line, a taper above it to a pull stud.
const SHRINK: [[f64; 2]; 8] = [
    [0.0, -60.0],
    [10.0, -60.0],
    [10.0, -20.0],
    [31.5, -20.0],
    [31.5, 0.0],
    [22.0, 0.0],
    [12.0, 60.0],
    [0.0, 60.0],
];

#[test]
fn a_part_hanging_from_the_gauge_line_is_a_holder_of_its_outline_below_it() {
    let (v, t) = turned_mesh(&SHRINK, 48, 0.0);
    let h = holder_from_mesh(&v, &t, 0.01).unwrap();
    assert!((h.gauge_length - 60.0).abs() < 1e-9);
    // The nose, the flange, closed on the axis at the gauge line; the
    // taper above it is no part of the outline.
    assert_close(
        &h.outline,
        &[
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 40.0],
            [31.5, 40.0],
            [31.5, 60.0],
            [0.0, 60.0],
        ],
    );
    // The picture keeps it all, h up from the nose.
    let hs: Vec<f32> = h.mesh.vertices.iter().map(|v| v[2]).collect();
    assert_eq!(hs.iter().copied().fold(f32::INFINITY, f32::min), 0.0);
    assert_eq!(hs.iter().copied().fold(f32::NEG_INFINITY, f32::max), 120.0);
    assert_eq!(h.mesh.triangles.len(), t.len());
}

#[test]
fn a_part_drawn_nose_up_is_turned_over() {
    // Its part below the gauge line drawn standing on XY, nose up (no
    // taper: nothing below the XY plane).
    let up: Vec<[f64; 2]> = SHRINK[..5]
        .iter()
        .map(|p| [p[0], -p[1]])
        .chain([[0.0, 0.0]])
        .collect();
    let (v, t) = turned_mesh(&up, 48, 0.0);
    let hanging = holder_from_mesh(
        &turned_mesh(&SHRINK, 48, 0.0).0,
        &turned_mesh(&SHRINK, 48, 0.0).1,
        0.01,
    )
    .unwrap();
    let turned = holder_from_mesh(&v, &t, 0.01).unwrap();
    assert!((turned.gauge_length - 60.0).abs() < 1e-9);
    assert_close(&turned.outline, &hanging.outline);
}

#[test]
fn a_gauge_line_inside_a_slice_cuts_it() {
    // The flange running on above the gauge line to z = 10.
    let mut p = SHRINK;
    p[4] = [31.5, 10.0];
    p[5] = [22.0, 10.0];
    let (v, t) = turned_mesh(&p, 48, 0.0);
    let h = holder_from_mesh(&v, &t, 0.01).unwrap();
    let n = h.outline.len();
    assert_close(&h.outline[n - 2..], &[[31.5, 60.0], [0.0, 60.0]]);
}

#[test]
fn a_part_off_the_axis_flat_or_too_big_is_refused_in_words() {
    let (v, t) = turned_mesh(&SHRINK, 48, 5.0);
    let off = holder_from_mesh(&v, &t, 0.01).unwrap_err().to_string();
    assert!(off.contains("not round about the Z axis"), "{off}");
    let flat = [[0.0, 0.0], [10.0, 0.0], [0.0, 0.0]];
    let (v, t) = turned_mesh(&flat, 8, 0.0);
    let none = holder_from_mesh(&v, &t, 0.01).unwrap_err().to_string();
    assert!(none.contains("nothing below the gauge line"), "{none}");
    let (v, t) = turned_mesh(&SHRINK, 8000, 0.0);
    let big = holder_from_mesh(&v, &t, 0.01).unwrap_err().to_string();
    assert!(big.contains("at most 100000"), "{big}");
    assert!(holder_from_mesh(&[], &[], 0.01).is_err());
}
