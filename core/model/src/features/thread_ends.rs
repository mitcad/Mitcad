// SPDX-License-Identifier: MIT
//! The plane of a modelled thread's flat end whose face is the body's now
//! (mitcad#7056).
//!
//! Where a thread fills the band between a cylinder's face and its crest, or
//! its cut stops short of the body's end, the thread has a flat ring at its
//! end, named as its pieces are (`F3:high_thread(F2:side0)#0`), and a sketch
//! or a plane can lie on it. Where that ring lies on the body's end face, a
//! later join makes the two one face, which keeps the body face's names
//! alone (mitcad#3554), and since mitcad#4599 the thread's own cut joins the
//! ring beyond its crest so. The stored name then finds nothing, or another,
//! curved piece of the thread that has the number now.
//!
//! A plane reference to a piece of a thread can only have meant its flat end:
//! no other piece is planar. It is found again as the one flat end the
//! thread has at the end the name counts from, else as the one plane face
//! square to the thread's axis that the pieces of that end meet.

use std::str::FromStr;

use super::renamed::{counted_from, same_thread, thread_piece};
use crate::datum::SurfaceGeometry;
use crate::kernel::Kernel;
use crate::topo::{EdgeName, FaceName};

/// How far from square to the thread's axis an end face may lie (the sine of
/// the angle).
const SQUARE: f64 = 1e-6;

/// The planar face `face`, a modelled thread's piece that is gone or not
/// planar, lies in now; None for another face, or where the body has none or
/// several it could be.
pub(super) fn flat_end<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    face: &FaceName,
) -> Option<FaceName> {
    use mitcad_vec3::{cross, norm, unit};
    if !thread_piece(face) {
        return None;
    }
    let (end, _) = counted_from(face)?;
    let listed: Vec<(Vec<FaceName>, String)> = kernel
        .faces(shape)
        .ok()?
        .into_iter()
        .map(|info| {
            let names = info
                .names
                .iter()
                .filter_map(|n| FaceName::from_str(n).ok())
                .collect();
            (names, info.surface)
        })
        .collect();
    // The thread's pieces counted from that end, and one of the thread's
    // cylinders for its axis.
    let mut at_end: Vec<(&FaceName, bool)> = Vec::new();
    let mut axis = None;
    for (names, surface) in &listed {
        let Some(piece) = names.iter().find(|n| same_thread(n, face)) else {
            continue;
        };
        if names
            .iter()
            .filter(|n| same_thread(n, face))
            .find_map(counted_from)
            .is_some_and(|(from, _)| from == end)
        {
            at_end.push((piece, surface == "plane"));
        }
        if axis.is_none()
            && surface == "cylinder"
            && let Ok(SurfaceGeometry::Cylinder { axis: along, .. }) =
                kernel.face_geometry(shape, piece)
        {
            axis = unit(along);
        }
    }
    let flat: Vec<&FaceName> = at_end
        .iter()
        .filter(|(_, planar)| *planar)
        .map(|(piece, _)| *piece)
        .collect();
    match flat.as_slice() {
        [] => {}
        [one] => return Some((*one).clone()),
        _ => return None,
    }
    let axis = axis?;
    let mut found: Option<&FaceName> = None;
    for (names, surface) in &listed {
        let Some(name) = names.first() else {
            continue;
        };
        if surface != "plane" || names.iter().any(|n| same_thread(n, face)) {
            continue;
        }
        let meets = at_end.iter().any(|(piece, _)| {
            kernel.count_edges(shape, &EdgeName::new((*piece).clone(), name.clone())) > 0
        });
        if !meets {
            continue;
        }
        let square = matches!(
            kernel.face_geometry(shape, name),
            Ok(SurfaceGeometry::Plane { normal, .. })
                if unit(normal).is_some_and(|n| norm(cross(n, axis)) <= SQUARE)
        );
        if !square {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(name);
    }
    found.cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{MockKernel, MockShape};

    fn face(text: &str) -> FaceName {
        text.parse().unwrap()
    }

    /// A thread along z whose crest is a cylinder, between the body's two
    /// end faces, with a slot's wall across it.
    fn threaded(kernel: &MockKernel, edges: &[(&str, &str)]) -> MockShape {
        let mut surfaces = kernel.surfaces.borrow_mut();
        let mut set = |name: &str, surface: SurfaceGeometry| {
            surfaces.insert(name.to_owned(), surface);
        };
        let screw = || SurfaceGeometry::Other {
            kind: "bspline".to_owned(),
        };
        set("F2:low_thread(F1:side0)#0", screw());
        set("F2:high_thread(F1:side0)#0", screw());
        set(
            "F2:high_thread(F1:side0)#1",
            SurfaceGeometry::Cylinder {
                origin: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                radius: 5.0,
            },
        );
        for (name, normal) in [
            ("F1:top", [0.0, 0.0, 1.0]),
            ("F1:bottom", [0.0, 0.0, -1.0]),
            ("F3:side1", [1.0, 0.0, 0.0]),
        ] {
            set(
                name,
                SurfaceGeometry::Plane {
                    origin: [0.0; 3],
                    normal,
                },
            );
        }
        drop(surfaces);
        MockShape {
            history: String::new(),
            faces: [
                "F1:bottom",
                "F1:top",
                "F2:high_thread(F1:side0)#0",
                "F2:high_thread(F1:side0)#1",
                "F2:low_thread(F1:side0)#0",
                "F3:side1",
            ]
            .into_iter()
            .map(face)
            .collect(),
            edges: edges.iter().map(|(a, b)| (face(a), face(b))).collect(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        }
    }

    const EDGES: [(&str, &str); 4] = [
        ("F1:top", "F2:high_thread(F1:side0)#1"),
        ("F1:bottom", "F2:low_thread(F1:side0)#0"),
        ("F3:side1", "F2:high_thread(F1:side0)#0"),
        ("F3:side1", "F2:low_thread(F1:side0)#0"),
    ];

    /// The flat end joined with the body's end face is found as it: the one
    /// at the end the name counts from, not the slot's wall, whether the
    /// number is a curved piece's now or nothing's.
    #[test]
    fn a_threads_flat_end_is_found_as_the_bodys_end_face() {
        let kernel = MockKernel::default();
        let shape = threaded(&kernel, &EDGES);
        let found = |name: &str| flat_end(&kernel, &shape, &face(name));
        assert_eq!(found("F2:high_thread(F1:side0)#0"), Some(face("F1:top")));
        assert_eq!(found("F2:high_thread(F1:side0)#7"), Some(face("F1:top")));
        assert_eq!(found("F2:low_thread(F1:side0)#2"), Some(face("F1:bottom")));
        // No end told, or no thread's piece.
        assert_eq!(found("F2:thread(F1:side0)#2"), None);
        assert_eq!(found("F1:side0#2"), None);
    }

    /// Two faces square to the axis at that end: neither is taken.
    #[test]
    fn two_end_faces_are_no_answer() {
        let kernel = MockKernel::default();
        let mut edges = EDGES.to_vec();
        edges.push(("F1:bottom", "F2:high_thread(F1:side0)#0"));
        let shape = threaded(&kernel, &edges);
        assert_eq!(
            flat_end(&kernel, &shape, &face("F2:high_thread(F1:side0)#4")),
            None
        );
    }
}
