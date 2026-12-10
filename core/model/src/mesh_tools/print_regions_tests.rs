// SPDX-License-Identifier: MIT
//! Print Regions (mitcad#3837) on synthetic meshes: a box and a sloped
//! solid (a wedge whose top rises along X), painted by height bands, angle
//! growths, lassos and brushes, added and taken out, and split into closed
//! pieces; the splits it cannot close refused in words.

use mitcad_vec3::{dot, sub};

use super::super::check::{crossings, openings};
use super::super::region::{Brush, Lasso};
use super::super::synthetic::noisy_box;
use super::super::{Point, TriangleMesh, area, centroid, corners, submesh, unit_normal, volume};
use super::{PickBy, RegionPick, cut_at_height, paint, split};

fn add(by: PickBy) -> RegionPick {
    RegionPick { by, remove: false }
}

fn remove(by: PickBy) -> RegionPick {
    RegionPick { by, remove: true }
}

fn band(from: f64, to: f64) -> PickBy {
    PickBy::Height { from, to }
}

fn grown(seed: Point, degrees: f64) -> PickBy {
    PickBy::Angle {
        seed,
        angle: degrees.to_radians(),
    }
}

/// A 10 mm box of 4 by 4 squares a face, its vertices shared.
fn cube() -> TriangleMesh {
    noisy_box([10.0; 3], 4, 0.0)
}

/// A wedge 20 mm along X, 10 mm along Y, its top sloping from z 5 at x 0
/// to z 15 at x 20 (2000 mm³): eight corners, each face two triangles
/// facing out.
fn sloped() -> TriangleMesh {
    let vertices: Vec<Point> = vec![
        [0.0, 0.0, 0.0],
        [20.0, 0.0, 0.0],
        [20.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 5.0],
        [20.0, 0.0, 15.0],
        [20.0, 10.0, 15.0],
        [0.0, 10.0, 5.0],
    ];
    let quads: [[u32; 4]; 6] = [
        [0, 1, 2, 3],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let middle = [10.0, 5.0, 5.0];
    let mut triangles = Vec::new();
    for q in quads {
        let p = [q[0], q[1], q[2]].map(|v| vertices[v as usize]);
        let out = sub(centroid(&p), middle);
        let q = if dot(unit_normal(&p), out) < 0.0 {
            [q[3], q[2], q[1], q[0]]
        } else {
            q
        };
        triangles.push([q[0], q[1], q[2]]);
        triangles.push([q[0], q[2], q[3]]);
    }
    TriangleMesh {
        vertices,
        triangles,
    }
}

fn region_area(mesh: &TriangleMesh, owner: &[Option<usize>], region: Option<usize>) -> f64 {
    (0..mesh.triangles.len())
        .filter(|t| owner[*t] == region)
        .map(|t| area(&corners(mesh, t)))
        .sum()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn the_sloped_solid_is_closed_and_faces_out() {
    let mesh = sloped();
    assert!(openings(&mesh).closed());
    assert!(near(volume(&mesh), 2000.0), "{}", volume(&mesh));
}

#[test]
fn a_cut_at_a_height_keeps_the_mesh_closed_and_its_shape() {
    for mesh in [cube(), sloped()] {
        let cut = cut_at_height(&cut_at_height(&mesh, 3.0), 7.0);
        assert!(cut.triangles.len() > mesh.triangles.len());
        assert!(openings(&cut).closed());
        assert!(near(volume(&cut), volume(&mesh)));
        // No triangle reaches across either height.
        for t in 0..cut.triangles.len() {
            let z = corners(&cut, t).map(|p| p[2]);
            for h in [3.0, 7.0] {
                let low = z.iter().any(|z| *z < h - 1e-9);
                let high = z.iter().any(|z| *z > h + 1e-9);
                assert!(!(low && high), "{z:?} across {h}");
            }
        }
    }
}

#[test]
fn a_height_band_takes_the_walls_between_the_heights() {
    let painted = paint(&cube(), &[vec![add(band(3.0, 7.0))]]).unwrap();
    // Four walls 10 mm wide and 4 mm high.
    assert!(near(
        region_area(&painted.mesh, &painted.owner, Some(0)),
        160.0
    ));
    assert!(near(
        region_area(&painted.mesh, &painted.owner, None),
        440.0
    ));
    for t in 0..painted.mesh.triangles.len() {
        let z = centroid(&corners(&painted.mesh, t))[2];
        assert_eq!(painted.owner[t] == Some(0), (3.0..=7.0).contains(&z));
    }
}

#[test]
fn a_band_on_the_sloped_solid_follows_the_slope() {
    let painted = paint(&sloped(), &[vec![add(band(6.0, 10.0))]]).unwrap();
    assert!(openings(&painted.mesh).closed());
    let taken = region_area(&painted.mesh, &painted.owner, Some(0));
    assert!(taken > 0.0);
    // The slope's part rises from z 6 at x 2 to z 10 at x 10.
    let slope: f64 = (0..painted.mesh.triangles.len())
        .filter(|t| painted.owner[*t] == Some(0))
        .filter(|t| unit_normal(&corners(&painted.mesh, *t))[2] > 0.5)
        .map(|t| area(&corners(&painted.mesh, t)))
        .sum();
    let rise = (8.0f64 * 8.0 + 4.0 * 4.0).sqrt() * 10.0;
    assert!(near(slope, rise), "{slope} {rise}");
}

#[test]
fn an_angle_growth_stops_at_sharp_edges() {
    let painted = paint(&cube(), &[vec![add(grown([5.0, 5.0, 10.0], 20.0))]]).unwrap();
    assert!(near(
        region_area(&painted.mesh, &painted.owner, Some(0)),
        100.0
    ));
    // With an angle above the box's edges, the whole box.
    let painted = paint(&cube(), &[vec![add(grown([5.0, 5.0, 10.0], 95.0))]]).unwrap();
    assert_eq!(painted.count(None), 0);
}

#[test]
fn picks_add_and_take_out_and_a_later_region_paints_over() {
    let regions = [
        // The whole box by height, the top taken out again.
        vec![add(band(0.0, 10.0)), remove(grown([5.0, 5.0, 10.0], 20.0))],
        // The bottom, painted over the first region.
        vec![add(grown([5.0, 5.0, 0.0], 20.0))],
    ];
    let painted = paint(&cube(), &regions).unwrap();
    let (mesh, owner) = (&painted.mesh, &painted.owner);
    assert!(near(region_area(mesh, owner, Some(0)), 400.0));
    assert!(near(region_area(mesh, owner, Some(1)), 100.0));
    assert!(near(region_area(mesh, owner, None), 100.0));
    // The regions merged into one: their picks in one list.
    let merged = [regions.concat()];
    let painted = paint(&cube(), &merged).unwrap();
    assert!(near(
        region_area(&painted.mesh, &painted.owner, Some(0)),
        500.0
    ));
}

#[test]
fn a_lasso_and_a_brush_pick_as_remove_region_does() {
    let lasso = Lasso {
        normal: [0.0, 0.0, 1.0],
        points: vec![
            [-1.0, -1.0, 12.0],
            [5.0, -1.0, 12.0],
            [5.0, 11.0, 12.0],
            [-1.0, 11.0, 12.0],
        ],
    };
    let brush = Brush {
        radius: 3.0,
        points: vec![[10.0, 5.0, 5.0]],
    };
    let painted = paint(
        &cube(),
        &[
            vec![add(PickBy::Lasso(lasso))],
            vec![add(PickBy::Brush(brush))],
        ],
    )
    .unwrap();
    // The lasso: the half of the top facing up within x 0 to 5.
    assert!(near(
        region_area(&painted.mesh, &painted.owner, Some(0)),
        50.0
    ));
    assert!(painted.count(Some(1)) > 0);
    for t in 0..painted.mesh.triangles.len() {
        if painted.owner[t] == Some(1) {
            assert!((centroid(&corners(&painted.mesh, t))[0] - 10.0).abs() < 1e-9);
        }
    }
}

#[test]
fn a_point_off_the_body_is_refused() {
    let error = paint(&cube(), &[vec![add(grown([50.0, 5.0, 5.0], 20.0))]]).unwrap_err();
    assert!(error.contains("does not lie on the body"), "{error}");
}

/// The pieces closed, not crossing themselves, filling the mesh's volume.
fn check_pieces(pieces: &[super::Piece], whole: f64) {
    let mut sum = 0.0;
    for piece in pieces {
        assert!(openings(&piece.mesh).closed());
        assert_eq!(crossings(&piece.mesh).pairs, 0);
        let v = volume(&piece.mesh);
        assert!(v > 0.0, "{v}");
        sum += v;
    }
    assert!(near(sum, whole), "{sum} {whole}");
}

#[test]
fn a_band_splits_the_box_into_three_closed_pieces() {
    let painted = paint(&cube(), &[vec![add(band(3.0, 7.0))]]).unwrap();
    let pieces = split(&painted, 1).unwrap();
    assert_eq!(pieces.len(), 3);
    assert_eq!(pieces[0].region, Some(0));
    assert_eq!(pieces[1].region, None);
    assert_eq!(pieces[2].region, None);
    assert!(near(volume(&pieces[0].mesh), 400.0));
    check_pieces(&pieces, 1000.0);
}

#[test]
fn a_band_splits_the_sloped_solid_into_closed_pieces() {
    let painted = paint(&sloped(), &[vec![add(band(6.0, 10.0))]]).unwrap();
    let pieces = split(&painted, 1).unwrap();
    assert_eq!(
        pieces.iter().map(|p| p.region).collect::<Vec<_>>(),
        [Some(0), None, None]
    );
    check_pieces(&pieces, 2000.0);
    // The band's piece lies between its heights.
    for p in &pieces[0].mesh.vertices {
        assert!(p[2] > 6.0 - 1e-9 && p[2] < 10.0 + 1e-9, "{p:?}");
    }
}

#[test]
fn the_top_of_the_sloped_solid_splits_off_at_one_flat_border() {
    // The top 3 mm by height: one border, flat; the rest below it.
    let painted = paint(&sloped(), &[vec![add(band(12.0, 15.0))]]).unwrap();
    let pieces = split(&painted, 1).unwrap();
    assert_eq!(pieces.len(), 2);
    check_pieces(&pieces, 2000.0);
}

#[test]
fn splits_that_cannot_close_are_refused_in_words() {
    // A flat face alone has nothing inside it.
    let top = paint(&cube(), &[vec![add(grown([5.0, 5.0, 10.0], 20.0))]]).unwrap();
    let error = split(&top, 1).unwrap_err();
    assert!(error.contains("flat area"), "{error}");
    // The top and a wall: their border bends round the box's edge.
    let corner = paint(
        &cube(),
        &[vec![
            add(grown([5.0, 5.0, 10.0], 20.0)),
            add(grown([10.0, 5.0, 5.0], 20.0)),
        ]],
    )
    .unwrap();
    let error = split(&corner, 1).unwrap_err();
    assert!(error.contains("does not lie in one plane"), "{error}");
    // An open mesh.
    let mesh = cube();
    let open = submesh(&mesh, |t| t != 0);
    let painted = paint(&open, &[vec![add(band(3.0, 7.0))]]).unwrap();
    let error = split(&painted, 1).unwrap_err();
    assert!(error.contains("open"), "{error}");
}
