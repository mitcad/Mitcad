// SPDX-License-Identifier: MIT
//! Binary glTF files joined into one (mitcad#2387): the parts side by side
//! under nodes of their own, every index moved, the images carried over.

use crate::testfile::{self, Form, TestMesh, TestNode, TestScene};
use crate::{GlbPart, IDENTITY, Matrix, join_glb, multiply, read};

fn boxed(name: &str, size: [f32; 3]) -> Vec<u8> {
    let scene = TestScene {
        nodes: vec![TestNode::named(name, Some(0), &[])],
        roots: vec![0],
        meshes: vec![TestMesh {
            name: Some(name.to_lowercase()),
            primitives: vec![testfile::box_primitive(size, None)],
        }],
        ..TestScene::default()
    };
    testfile::write(&scene, &Form::Glb).0
}

/// Where a node's mesh lies along X in the scene: its lowest and highest x.
fn x_range(bytes: &[u8], named: &str) -> (f64, f64) {
    let gltf = read(bytes, None).unwrap();
    let mut stack: Vec<(usize, Matrix)> = gltf.roots.iter().map(|r| (*r, IDENTITY)).collect();
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    while let Some((i, above)) = stack.pop() {
        let node = &gltf.nodes[i];
        let world = multiply(&above, &node.matrix);
        if node.name.as_deref() == Some(named) {
            let mesh = &gltf.meshes[node.mesh.unwrap()];
            for p in mesh.primitives.iter().flat_map(|p| &p.positions) {
                let x = world[0][0] * p[0] + world[0][1] * p[1] + world[0][2] * p[2] + world[0][3];
                low = low.min(x);
                high = high.max(x);
            }
        }
        for c in &node.children {
            stack.push((*c, world));
        }
    }
    (low, high)
}

#[test]
fn one_file_is_its_own_view() {
    let bytes = boxed("Bracket", [0.1, 0.1, 0.1]);
    let joined = join_glb(&[GlbPart {
        name: "bracket.mitcad",
        bytes: &bytes,
    }])
    .unwrap();
    assert_eq!(joined, bytes);
}

#[test]
fn designs_stand_side_by_side_under_their_own_nodes() {
    let first = boxed("Plate", [0.2, 0.01, 0.1]);
    let second = boxed("Pin", [0.05, 0.3, 0.05]);
    let joined = join_glb(&[
        GlbPart {
            name: "plate.mitcad",
            bytes: &first,
        },
        GlbPart {
            name: "pin.mitcad",
            bytes: &second,
        },
    ])
    .unwrap();
    assert!(crate::is_glb(&joined));
    let gltf = read(&joined, None).unwrap();
    assert!(gltf.notes.is_empty(), "{:?}", gltf.notes);
    let roots: Vec<Option<&str>> = gltf
        .roots
        .iter()
        .map(|r| gltf.nodes[*r].name.as_deref())
        .collect();
    assert_eq!(roots, vec![Some("plate.mitcad"), Some("pin.mitcad")]);
    assert_eq!(gltf.meshes.len(), 2);
    // The plate from 0 to 0.2 m, then a gap of a tenth of the largest
    // design (0.3 m), then the pin.
    let (plate_low, plate_high) = x_range(&joined, "Plate");
    let (pin_low, pin_high) = x_range(&joined, "Pin");
    assert!(plate_low.abs() < 1e-6 && (plate_high - 0.2).abs() < 1e-6);
    assert!((pin_low - 0.23).abs() < 1e-6, "{pin_low}");
    assert!((pin_high - 0.28).abs() < 1e-6, "{pin_high}");
    // Each mesh reads its own triangles from the shared buffer.
    for mesh in &gltf.meshes {
        assert_eq!(mesh.primitives[0].triangles.len(), 12);
    }
}

#[test]
fn textures_and_images_follow_their_materials() {
    let crate_file = testfile::write(&testfile::textured_cube(), &Form::Glb).0;
    let plain = boxed("Block", [1.0, 1.0, 1.0]);
    let joined = join_glb(&[
        GlbPart {
            name: "block.mitcad",
            bytes: &plain,
        },
        GlbPart {
            name: "crate.mitcad",
            bytes: &crate_file,
        },
    ])
    .unwrap();
    let gltf = read(&joined, None).unwrap();
    assert!(gltf.notes.is_empty(), "{:?}", gltf.notes);
    let wood = gltf
        .materials
        .iter()
        .find(|m| m.name.as_deref() == Some("Wood"))
        .expect("the crate's material");
    let image = &gltf.images[wood.base_color_image.expect("its base colour image")];
    assert_eq!(image.bytes.as_deref(), Some(testfile::png().as_slice()));
    assert_eq!(gltf.images.len(), 2);
    // The crate's texture coordinates came along with its mesh.
    assert!(gltf.meshes.iter().any(|m| m.primitives[0].uvs.is_some()));
}

#[test]
fn a_file_that_is_no_glb_is_refused_in_words() {
    let good = boxed("Plate", [0.2, 0.01, 0.1]);
    let error = join_glb(&[
        GlbPart {
            name: "plate.mitcad",
            bytes: &good,
        },
        GlbPart {
            name: "broken.mitcad",
            bytes: b"glTF\x02\x00\x00\x00\x10\x00",
        },
    ])
    .unwrap_err();
    assert!(error.words.contains("damaged"), "{error}");
    assert!(join_glb(&[]).is_err());
}
