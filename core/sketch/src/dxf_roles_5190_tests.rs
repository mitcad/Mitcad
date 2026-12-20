// SPDX-License-Identifier: MIT
//! Insert DXF with each entity's role (mitcad#5190): the caller says which
//! of a drawing's entities are construction geometry and which center
//! lines, as a sketch's copy carries them through a drawing; the layers
//! say nothing. A center line is a line (any other curve so marked is
//! construction geometry), and a construction point is a point of its own,
//! never a curve's end.

use mitcad_dxf::{Drawing, Geometry, Point2, Units};

use super::dxf::{DxfRole, insert_drawing, insert_drawing_as};
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::{Entity, EntityKind};

fn line(a: [f64; 2], b: [f64; 2]) -> Geometry {
    Geometry::Line {
        start: Point2::new(a[0], a[1]),
        end: Point2::new(b[0], b[1]),
    }
}

/// A profile line on the layer `construction`, a construction line, a
/// center line, a circle marked a center line, a construction point of
/// its own, a construction point at the profile line's start and a
/// profile point; with the role of each.
fn drawing() -> (Drawing, Vec<DxfRole>) {
    let mut drawing = Drawing::new(Units::Millimeters);
    drawing.push("construction", line([0.0, 0.0], [30.0, 0.0]));
    drawing.push("0", line([0.0, 10.0], [30.0, 10.0]));
    drawing.push("0", line([-5.0, 20.0], [35.0, 20.0]));
    drawing.push(
        "0",
        Geometry::Circle {
            center: Point2::new(60.0, 0.0),
            radius: 5.0,
        },
    );
    drawing.push("0", Geometry::Point(Point2::new(50.0, 50.0)));
    drawing.push("0", Geometry::Point(Point2::new(0.0, 0.0)));
    drawing.push("construction", Geometry::Point(Point2::new(70.0, 50.0)));
    let roles = vec![
        DxfRole::Profile,
        DxfRole::Construction,
        DxfRole::CenterLine,
        DxfRole::CenterLine,
        DxfRole::Construction,
        DxfRole::Construction,
        DxfRole::Profile,
    ];
    (drawing, roles)
}

/// The drawing inserted into a new sketch, which must solve, moved by
/// (100, 0): the result and the sketch's entities.
fn inserted(roles: Option<&[DxfRole]>) -> (super::dxf::DxfInsert, Vec<Entity>) {
    let (drawing, all) = drawing();
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let roles = roles.unwrap_or(&all);
    let result = insert_drawing_as(&mut edit, &drawing, [100.0, 0.0], roles).unwrap();
    edit.solved().unwrap();
    (result, edit.def.entities.clone())
}

/// The entity of `entities` whose point lies at `at`, or the line that
/// starts there.
fn point_at(entities: &[Entity], at: [f64; 2]) -> &Entity {
    entities
        .iter()
        .find(|e| matches!(e.kind, EntityKind::Point { at: p } if p == at))
        .unwrap_or_else(|| panic!("no point at {at:?}"))
}

fn line_from(entities: &[Entity], at: [f64; 2]) -> &Entity {
    let start = point_at(entities, at).id;
    entities
        .iter()
        .find(|e| matches!(e.kind, EntityKind::Line { start: s, .. } if s == start))
        .unwrap_or_else(|| panic!("no line from {at:?}"))
}

fn centerline(e: &Entity) -> bool {
    matches!(
        e.kind,
        EntityKind::Line {
            centerline: true,
            ..
        }
    )
}

#[test]
fn each_entity_comes_as_its_role_says_whatever_its_layer() {
    let (result, entities) = inserted(None);
    assert_eq!(result.curves, 4, "{result:?}");
    assert_eq!(result.construction, 2, "{result:?}");
    assert_eq!(result.center_lines, 1, "{result:?}");
    assert_eq!(result.construction_points, 1, "{result:?}");

    // On the layer `construction`, yet profile geometry.
    let profile = line_from(&entities, [100.0, 0.0]);
    assert!(!profile.construction && !centerline(profile));
    let construction = line_from(&entities, [100.0, 10.0]);
    assert!(construction.construction && !centerline(construction));
    // A center line is no construction geometry.
    let center = line_from(&entities, [95.0, 20.0]);
    assert!(centerline(center) && !center.construction);
    // A circle marked a center line: construction geometry; its center is
    // no construction point.
    let circle = entities
        .iter()
        .find(|e| matches!(e.kind, EntityKind::Circle { .. }))
        .unwrap();
    assert!(circle.construction);
    assert!(!point_at(&entities, [160.0, 0.0]).construction);

    // A construction point of its own; one at the profile line's start is
    // that line's end, no construction point; a profile point on the layer
    // `construction` stays a profile point.
    assert!(point_at(&entities, [150.0, 50.0]).construction);
    assert!(!point_at(&entities, [100.0, 0.0]).construction);
    assert!(!point_at(&entities, [170.0, 50.0]).construction);
}

#[test]
fn without_roles_everything_is_profile_geometry_as_before() {
    let (drawing, _) = drawing();
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let result = insert_drawing(&mut edit, &drawing, [0.0, 0.0]).unwrap();
    assert_eq!(
        (
            result.construction,
            result.center_lines,
            result.construction_points
        ),
        (0, 0, 0)
    );
    assert!(
        edit.def
            .entities
            .iter()
            .all(|e| !e.construction && !centerline(e))
    );

    // Fewer roles than entities: the rest are profile geometry.
    let (result, entities) = inserted(Some(&[DxfRole::Profile, DxfRole::Construction]));
    assert_eq!(result.construction, 1, "{result:?}");
    assert_eq!(result.center_lines + result.construction_points, 0);
    assert!(!centerline(line_from(&entities, [95.0, 20.0])));
}
