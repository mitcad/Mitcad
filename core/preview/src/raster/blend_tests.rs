// SPDX-License-Identifier: MIT
//! Transparent bodies on a transparent background (mitcad#7210).

use super::{BODY_COLOR, Mesh, Picture, Scene, Style, TRANSPARENT_OPACITY, blend, byte};
use super::{prepare, render};
use crate::args::Background;
use crate::camera::{Aabb, Frame, Projection, View, resolve_camera};
use crate::tests::box_mesh;

const WHITE: Background = Background::Color([255, 255, 255]);
/// A colour whose three components differ.
const ORANGE: [f64; 3] = [0.9, 0.5, 0.1];

fn body(transparent: bool) -> Mesh {
    Mesh {
        transparent,
        ..box_mesh([0.0, 0.0, 0.0], [20.0, 10.0, 5.0], ORANGE)
    }
}

/// The picture of the meshes, framed on [`body`].
fn picture(meshes: Vec<Mesh>, view: &View, background: Background, edges: bool) -> Picture {
    let frame = Frame {
        bounds: Some(Aabb {
            min: [0.0, 0.0, 0.0],
            max: [20.0, 10.0, 5.0],
        }),
        explicit: false,
    };
    let (camera, _) = resolve_camera(view, Some(Projection::Perspective), frame, 4.0 / 3.0, &[])
        .expect("a camera");
    let scene = Scene {
        meshes,
        ..Scene::default()
    };
    render(
        &prepare(&scene),
        &camera,
        [96, 72],
        &Style { background, edges },
    )
}

/// The body has the colours it has as an opaque one, at a quarter cover.
#[test]
fn a_transparent_body_keeps_its_colour_on_a_transparent_background() {
    for view in [View::default(), View::Named("front".into())] {
        let opaque = picture(vec![body(false)], &view, Background::Transparent, false);
        let faint = picture(vec![body(true)], &view, Background::Transparent, false);
        assert_eq!(faint.channels, 4);
        let mut inside = 0;
        for (o, f) in opaque.pixels.chunks(4).zip(faint.pixels.chunks(4)) {
            assert_eq!(o[..3], f[..3], "the colour as the opaque body's");
            match o[3] {
                255 => {
                    assert_eq!(f[3], 64);
                    inside += 1;
                }
                0 => assert_eq!(f[3], 0),
                _ => assert!(f[3] > 0 && f[3] < 64, "the body's border"),
            }
        }
        assert!(inside > 500, "{inside} pixels of the body");
    }
}

/// Laid over white, the picture with a transparent background is the one
/// drawn on white, but for the bytes' roundings.
#[test]
fn a_transparent_picture_over_white_is_the_white_one() {
    let sheet = Mesh {
        double_sided: true,
        ..body(true)
    };
    let behind = box_mesh([5.0, 12.0, -2.0], [15.0, 16.0, 9.0], BODY_COLOR);
    let before = Mesh {
        transparent: true,
        ..box_mesh([5.0, -6.0, 1.0], [12.0, -2.0, 4.0], BODY_COLOR)
    };
    // One layer rounds once in each picture. More layers at a sample, and
    // edges beside the body in a pixel, add their own roundings.
    let cases = [
        ("alone", vec![body(true)], false, 1),
        ("with edges", vec![body(true)], true, 3),
        ("a sheet's two sides", vec![sheet], false, 3),
        (
            "before an opaque body and behind a transparent one",
            vec![body(true), behind, before],
            true,
            3,
        ),
    ];
    for (name, meshes, edges, rounding) in cases {
        let view = View::default();
        let clear = picture(meshes.clone(), &view, Background::Transparent, edges);
        let white = picture(meshes, &view, WHITE, edges);
        let mut faint = 0;
        for (c, w) in clear.pixels.chunks(4).zip(white.pixels.chunks(3)) {
            if c[3] == 255 {
                assert_eq!(c[..3], *w, "{name}: a fully covered pixel");
                continue;
            }
            faint += usize::from(c[3] > 0);
            let cover = f64::from(c[3]) / 255.0;
            for (&seen, &drawn) in c.iter().zip(w) {
                let over = (f64::from(seen) * cover + 255.0 * (1.0 - cover)).round() as i32;
                assert!(
                    (over - i32::from(drawn)).abs() <= rounding,
                    "{name}: {c:?} over white is not {w:?}"
                );
            }
        }
        assert!(faint > 500, "{name}: {faint} pixels seen through");
    }
}

/// On a sample that is fully covered, so on every other background, the
/// blend is the plain mix of the two colours, to the byte.
#[test]
fn blending_over_a_covered_sample_is_the_plain_mix() {
    let o = TRANSPARENT_OPACITY;
    for behind in 0..=255u8 {
        for step in 0..=300 {
            let c = f64::from(step) / 300.0;
            let mut pixel = [behind, 0, 255, 255];
            blend(&mut pixel, [c; 3], o);
            let mix = |p: u8| byte(c * o + f64::from(p) / 255.0 * (1.0 - o));
            assert_eq!(pixel, [mix(behind), mix(0), mix(255), 255]);
        }
    }
}
