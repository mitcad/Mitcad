// SPDX-License-Identifier: MIT
//! Images in a preview picture (mitcad#7204): an image's pixels on its
//! plane, faded, behind a body, over it, under a transparent one, under the
//! edges, in the order they lie in, cut with a body, and made smaller.

use std::sync::Arc;

use super::{ImageMesh, Inspection, Picture, Scene, Style, Texture, prepare, render_with};
use crate::args::Background;
use crate::camera::{Camera, Projection};
use crate::inspect::Section;
use crate::overlay::OverlayMesh;
use crate::tests::box_mesh;

const SIZE: u32 = 100;
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 3] = [255; 3];
/// Red (the scene's own) at half opacity (128 of 255) on white.
const PINK: [u8; 3] = [255, 127, 127];
/// A pixel half an edge's, half the red image's.
const RED_AND_EDGE: [u8; 3] = [176, 51, 54];

/// Looking down on the origin, +Y up, a millimetre a pixel.
fn top() -> Camera {
    Camera {
        eye: [0.0, 0.0, 200.0],
        target: [0.0; 3],
        up: [0.0, 1.0, 0.0],
        projection: Projection::Orthographic,
        height: f64::from(SIZE),
        fov: 45.0,
    }
}

fn plain(color: [u8; 4]) -> Texture {
    Texture::new(2, 2, vec![color; 4]).unwrap()
}

/// An image 80 mm wide and high about the origin at the height `z`.
fn image(texture: Texture, z: f64, opacity: f64, through: bool) -> ImageMesh {
    ImageMesh {
        vertices: vec![
            [-40.0, 40.0, z],
            [40.0, 40.0, z],
            [40.0, -40.0, z],
            [-40.0, -40.0, z],
        ],
        normals: Vec::new(),
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        triangles: vec![[0, 3, 2], [0, 2, 1]],
        lift: 0.0,
        texture: Arc::new(texture),
        opacity,
        through,
    }
}

/// A 20 mm box about the origin, 10 mm high from z = 0.
fn boxed(images: Vec<ImageMesh>) -> Scene {
    Scene {
        meshes: vec![box_mesh([-10.0, -10.0, 0.0], [10.0, 10.0, 10.0], [0.5; 3])],
        images,
        ..Scene::default()
    }
}

fn drawn(scene: &Scene, background: Background, section: Option<Section>) -> Picture {
    render_with(
        &prepare(scene),
        &top(),
        [SIZE, SIZE],
        &Style {
            background,
            edges: true,
        },
        &Inspection {
            section,
            ..Inspection::default()
        },
    )
}

fn on_white(scene: &Scene) -> Picture {
    drawn(scene, Background::Color(WHITE), None)
}

/// The pixel where the design's `(x, y)` is seen.
fn at(picture: &Picture, x: f64, y: f64) -> Vec<u8> {
    let half = f64::from(SIZE) / 2.0;
    let (column, row) = ((half + x) as usize, (half - y) as usize);
    let start = (row * SIZE as usize + column) * picture.channels;
    picture.pixels[start..start + picture.channels].to_vec()
}

#[test]
fn an_image_lies_on_its_corners_with_its_top_left_pixel_first() {
    let four = Texture::new(2, 2, vec![RED, BLUE, [0, 255, 0, 255], [0, 0, 0, 255]]).unwrap();
    let scene = Scene {
        images: vec![image(four, 0.0, 1.0, false)],
        ..Scene::default()
    };
    let picture = on_white(&scene);
    assert_eq!(at(&picture, -35.0, 35.0), [255, 0, 0]);
    assert_eq!(at(&picture, 35.0, 35.0), [0, 0, 255]);
    assert_eq!(at(&picture, -35.0, -35.0), [0, 255, 0]);
    assert_eq!(at(&picture, 35.0, -35.0), [0, 0, 0]);
    // Nothing past its sides.
    for (x, y) in [(-42.0, 0.0), (42.0, 0.0), (0.0, 42.0), (0.0, -42.0)] {
        assert_eq!(at(&picture, x, y), WHITE);
    }
    assert_eq!(picture, on_white(&scene), "the same picture again");
}

#[test]
fn a_body_hides_an_image_behind_it_unless_it_is_drawn_through() {
    let without = on_white(&boxed(Vec::new()));
    let body = at(&without, 0.0, 0.0);
    // The box's right side is seen between the pixels at 9 and at 10: its
    // edge takes half of each.
    let edge = at(&without, 9.0, 0.0);
    assert_ne!(edge, body);
    // On the plane the box stands on: around the box, not on it, and the
    // box's outline over it.
    let below = on_white(&boxed(vec![image(plain(RED), 0.0, 1.0, false)]));
    assert_eq!(at(&below, 20.0, 0.0), [255, 0, 0]);
    assert_eq!(at(&below, 0.0, 0.0), body);
    assert_eq!(at(&below, 9.0, 0.0), edge);
    assert_eq!(at(&below, 10.0, 0.0), RED_AND_EDGE);
    // Over the box and its edges.
    let through = on_white(&boxed(vec![image(plain(RED), 0.0, 1.0, true)]));
    for x in [20.0, 0.0, 9.0, 10.0] {
        assert_eq!(at(&through, x, 0.0), [255, 0, 0]);
    }
    // One in front hides the box and its edges, one on its top face is over
    // the face.
    let above = on_white(&boxed(vec![image(plain(RED), 30.0, 1.0, false)]));
    for x in [0.0, 9.0, 10.0] {
        assert_eq!(at(&above, x, 0.0), [255, 0, 0]);
    }
    let on_top = on_white(&boxed(vec![image(plain(RED), 10.0, 1.0, false)]));
    assert_eq!(at(&on_top, 0.0, 0.0), [255, 0, 0]);
    // An edge on the image's plane stays over it.
    assert_eq!(at(&on_top, 9.0, 0.0), RED_AND_EDGE);
    assert_eq!(at(&on_top, 10.0, 0.0), RED_AND_EDGE);
}

#[test]
fn an_image_is_faded_by_its_opacity_and_its_own_alpha() {
    let one = |texture, opacity| {
        on_white(&Scene {
            images: vec![image(texture, 0.0, opacity, false)],
            ..Scene::default()
        })
    };
    assert_eq!(at(&one(plain(RED), 0.5), 0.0, 0.0), PINK);
    assert_eq!(at(&one(plain([255, 0, 0, 128]), 1.0), 0.0, 0.0), PINK);
    assert_eq!(at(&one(plain(RED), 0.0), 0.0, 0.0), WHITE);
    assert_eq!(at(&one(plain([255, 0, 0, 0]), 1.0), 0.0, 0.0), WHITE);
    // On a transparent background it keeps its colour and gives its cover.
    let clear = Scene {
        images: vec![image(plain(RED), 0.0, 0.5, false)],
        ..Scene::default()
    };
    let clear = drawn(&clear, Background::Transparent, None);
    assert_eq!(at(&clear, 0.0, 0.0), [255, 0, 0, 128]);
    assert_eq!(at(&clear, 45.0, 0.0), [0; 4]);
}

#[test]
fn images_are_laid_over_one_another_by_depth_then_in_order() {
    let blue = |z| image(plain(BLUE), z, 1.0, false);
    let red = |z| image(plain(RED), z, 1.0, false);
    let middle = |images| at(&on_white(&boxed(images)), 20.0, 0.0);
    // The nearer over the farther, in either order.
    assert_eq!(middle(vec![red(2.0), blue(1.0)]), [255, 0, 0]);
    assert_eq!(middle(vec![blue(1.0), red(2.0)]), [255, 0, 0]);
    // On one plane the later over the earlier.
    assert_eq!(middle(vec![red(1.0), blue(1.0)]), [0, 0, 255]);
    assert_eq!(middle(vec![blue(1.0), red(1.0)]), [255, 0, 0]);
}

#[test]
fn a_transparent_body_tints_the_image_behind_it_only() {
    let glass = |images| {
        let mut scene = boxed(images);
        scene.meshes[0].transparent = true;
        on_white(&scene)
    };
    let alone = at(&glass(Vec::new()), 0.0, 0.0);
    let behind = at(&glass(vec![image(plain(RED), -5.0, 1.0, false)]), 0.0, 0.0);
    // A quarter of the body over red instead of over white: the same red,
    // three quarters of the white gone from green and blue.
    assert!(behind[0].abs_diff(alone[0]) <= 1, "{alone:?} {behind:?}");
    for i in [1, 2] {
        let gone = i32::from(alone[i]) - i32::from(behind[i]);
        assert!((gone - 191).abs() <= 1, "{alone:?} {behind:?}");
    }
    let front = glass(vec![image(plain(RED), 20.0, 1.0, false)]);
    assert_eq!(at(&front, 0.0, 0.0), [255, 0, 0]);
}

/// A decal: on the box's top, lit as it and cut by a section with it.
fn decal(texture: Texture) -> ImageMesh {
    ImageMesh {
        vertices: vec![
            [-8.0, 8.0, 10.0],
            [8.0, 8.0, 10.0],
            [8.0, -8.0, 10.0],
            [-8.0, -8.0, 10.0],
        ],
        normals: vec![[0.0, 0.0, 1.0]; 4],
        ..image(texture, 0.0, 1.0, false)
    }
}

#[test]
fn a_decal_is_lit_as_its_face_cut_with_it_and_under_an_overlay() {
    // The colour of the box's faces: the decal cannot be told from the face.
    let same = decal(plain([128, 128, 128, 255]));
    let mut body = boxed(Vec::new());
    body.meshes[0].face_colors = vec![[128.0 / 255.0; 3]; 6];
    let face = at(&on_white(&body), 0.0, 0.0);
    body.images = vec![same];
    assert_eq!(at(&on_white(&body), 0.0, 0.0), face);
    // The half to the right cut away: the decal's too, an image reference
    // on the same plane whole.
    let section = Some(Section {
        origin: [0.0; 3],
        normal: [1.0, 0.0, 0.0],
    });
    let cut = |images| drawn(&boxed(images), Background::Color(WHITE), section);
    let half = cut(vec![decal(plain(RED))]);
    assert_eq!(at(&half, 5.0, 0.0), WHITE);
    assert_ne!(at(&half, -5.0, 0.0), at(&cut(Vec::new()), -5.0, 0.0));
    let whole = cut(vec![image(plain(RED), 10.0, 1.0, false)]);
    assert_eq!(at(&whole, 5.0, 0.0), [255, 0, 0]);
    // What an analysis finds on the face stays over the decal.
    let mut analysed = boxed(vec![decal(plain(RED))]);
    analysed.overlays = vec![OverlayMesh {
        triangles: vec![[[-8.0, -8.0, 10.0], [8.0, -8.0, 10.0], [8.0, 8.0, 10.0]]],
        color: [0, 200, 0],
        lift: 0.05,
    }];
    let analysed = on_white(&analysed);
    assert_eq!(at(&analysed, 5.0, -3.0), [0, 200, 0]);
    assert_ne!(at(&analysed, -5.0, 3.0), [0, 200, 0]);
}

#[test]
fn an_image_of_many_pixels_keeps_its_thin_lines() {
    // 1600 pixels on 80 of the picture, every twentieth column black: one
    // line in each pixel, a twentieth of its white gone all over the image.
    let side = 1600;
    let pixels = (0..side * side)
        .map(|i| match i % side % 20 {
            10 => [0, 0, 0, 255],
            _ => [255; 4],
        })
        .collect();
    let lines = Texture::new(side, side, pixels).unwrap();
    let picture = on_white(&Scene {
        images: vec![image(lines, 0.0, 1.0, false)],
        ..Scene::default()
    });
    let mut sum = 0u32;
    for x in -30..30 {
        let pixel = at(&picture, f64::from(x), 0.0);
        assert!(pixel[0] < 255, "no line at {x}: {pixel:?}");
        sum += u32::from(pixel[0]);
    }
    let mean = f64::from(sum) / 60.0;
    assert!((mean - 0.95 * 255.0).abs() < 3.0, "{mean}");
}

#[test]
fn a_large_image_is_made_smaller_with_its_sides_where_they_were() {
    // 5 x 1 pixels to at most 2: a whole factor of 3, the last pixel of
    // what is left.
    let row = vec![RED, RED, RED, BLUE, BLUE];
    let small = Texture::new(5, 1, row).unwrap().at_most(2);
    assert_eq!(small.size(), [2, 1]);
    assert_eq!(small.pixels, [RED, BLUE]);
    assert_eq!(small.span, [5.0 / 3.0, 1.0 / 3.0]);
    // A transparent pixel gives no colour.
    let half = Texture::new(2, 1, vec![RED, [0, 255, 0, 0]]).unwrap();
    assert_eq!(half.shrunk(2).pixels, [[255, 0, 0, 128]]);
    assert!(Texture::new(2, 2, vec![RED; 3]).is_none());
    assert!(Texture::new(0, 0, Vec::new()).is_none());
}
