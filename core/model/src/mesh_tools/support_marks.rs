// SPDX-License-Identifier: MIT
//! Support regions' marks on a body's triangles (mitcad#4406; the feature
//! in `features/support_regions.rs`, the 3MF export in
//! `exchange/support_marks.rs`): which triangles a slicer is to give
//! supports (an enforcer) or none (a blocker).
//!
//! A region takes whole faces, or the triangles a sketch profile covers:
//! the profile projected along its sketch's normal onto the body, the
//! triangles whose middles lie inside it as the normal sees them and with
//! nothing of the body between them and the sketch's plane (the triangles
//! the plane sees through the profile, on either side of it; one on the
//! plane is seen and hides those behind it, one standing across the plane
//! is not seen). A region with both takes what its profiles cover of its
//! faces. A later region overrides an earlier one where they overlap.
//!
//! The marks change no geometry: the export writes them on the triangles
//! of the mesh it writes, and the feature keeps the outlines of the marked
//! areas to draw where they are ([`outlines`]).

use std::collections::{BTreeMap, HashMap};

use mitcad_vec3::{add_scaled, cross, dot, norm, scale, sub};
use serde::{Deserialize, Serialize};

use super::bvh::Bvh;
use super::{Point, TriangleMesh};
use crate::profile::SketchFrame;

/// A triangle middle this near (mm) the sketch's plane lies on it: taken
/// whichever way it faces.
const ON_PLANE: f64 = 1e-4;

/// How far (mm) from its middle a triangle's line of sight to the plane
/// starts: what only touches the triangle does not hide it.
const CLEAR: f64 = 1e-6;

/// A triangle whose normal's part along the plane's normal is below this
/// (of 1) stands across the plane: the plane sees it edge on, not at all.
const FACING: f64 = 1e-6;

/// What a slicer does at a marked triangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportState {
    /// Supports are added under it whatever the slicer's overhang angle.
    Enforcer,
    /// No support is added under it.
    Blocker,
}

impl SupportState {
    /// The slicers' number of the state ([`mitcad_3mf::paint`]).
    pub fn code(self) -> u8 {
        match self {
            Self::Enforcer => mitcad_3mf::paint::ENFORCER,
            Self::Blocker => mitcad_3mf::paint::BLOCKER,
        }
    }

    /// The state's name in commands and messages.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Enforcer => "enforcer",
            Self::Blocker => "blocker",
        }
    }
}

/// An area of a sketch profile in the sketch's own coordinates: its outer
/// loop and its holes, sampled.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileArea {
    pub outline: Vec<[f64; 2]>,
    pub holes: Vec<Vec<[f64; 2]>>,
}

/// A sketch profile picked: its sketch's frame (in the body's coordinates)
/// and its areas.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfilePick {
    pub frame: SketchFrame,
    pub areas: Vec<ProfileArea>,
}

/// A region to mark: its state, its faces (by their indices, as the
/// triangles' faces give them) and its profiles.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkRegion {
    pub state: SupportState,
    pub faces: Vec<u32>,
    pub profiles: Vec<ProfilePick>,
}

/// The marks: each triangle's state (None: unmarked), and how many
/// triangles each region takes and each of its profiles covers, before
/// later regions override them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marks {
    pub states: Vec<Option<SupportState>>,
    pub taken: Vec<usize>,
    pub covered: Vec<Vec<usize>>,
}

/// The regions' marks on the mesh's triangles, `faces` each triangle's
/// face (one per triangle; the faces of a region with faces are looked up
/// in it).
pub fn mark(mesh: &TriangleMesh, faces: &[u32], regions: &[MarkRegion]) -> Marks {
    let count = mesh.triangles.len();
    let mut marks = Marks {
        states: vec![None; count],
        taken: Vec::with_capacity(regions.len()),
        covered: Vec::with_capacity(regions.len()),
    };
    // The tree for the lines of sight, made once when a profile needs it.
    let mut tree: Option<Bvh> = None;
    for region in regions {
        let on_faces = |t: usize| {
            region.faces.is_empty() || faces.get(t).is_some_and(|f| region.faces.contains(f))
        };
        let mut taken = vec![false; count];
        let mut covered = Vec::with_capacity(region.profiles.len());
        if region.profiles.is_empty() {
            for (t, take) in taken.iter_mut().enumerate() {
                *take = !region.faces.is_empty() && on_faces(t);
            }
        } else {
            let tree = tree.get_or_insert_with(|| Bvh::new(mesh));
            for profile in &region.profiles {
                let mut here = 0;
                for (t, take) in taken.iter_mut().enumerate() {
                    if on_faces(t) && covers(mesh, tree, profile, t) {
                        *take = true;
                        here += 1;
                    }
                }
                covered.push(here);
            }
        }
        let mut number = 0;
        for (state, take) in marks.states.iter_mut().zip(&taken) {
            if *take {
                *state = Some(region.state);
                number += 1;
            }
        }
        marks.taken.push(number);
        marks.covered.push(covered);
    }
    marks
}

fn corners(mesh: &TriangleMesh, t: usize) -> [Point; 3] {
    mesh.triangles[t].map(|v| mesh.vertices[v as usize])
}

/// Whether the profile covers triangle `t`: its middle inside the profile
/// seen along the sketch's normal, on the plane or with nothing of the
/// mesh between it and the plane.
fn covers(mesh: &TriangleMesh, tree: &Bvh, profile: &ProfilePick, t: usize) -> bool {
    let [a, b, c] = corners(mesh, t);
    let normal = cross(sub(b, a), sub(c, a));
    let area = norm(normal);
    if area <= 0.0 || !area.is_finite() {
        return false;
    }
    let normal = scale(normal, 1.0 / area);
    let middle = scale(
        [a[0] + b[0] + c[0], a[1] + b[1] + c[1], a[2] + b[2] + c[2]],
        1.0 / 3.0,
    );
    let frame = &profile.frame;
    let (x, y) = (frame.x_axis, frame.y_axis);
    let plane_normal = cross(x, y);
    let length = norm(plane_normal);
    if length <= 0.0 || !length.is_finite() {
        return false;
    }
    let plane_normal = scale(plane_normal, 1.0 / length);
    let from_origin = sub(middle, frame.origin);
    let point = [
        dot(from_origin, x) / dot(x, x),
        dot(from_origin, y) / dot(y, y),
    ];
    if !profile.areas.iter().any(|area| inside_area(area, point)) {
        return false;
    }
    let height = dot(from_origin, plane_normal);
    if height.abs() <= ON_PLANE {
        return true;
    }
    // Standing across the plane: seen edge on.
    if dot(normal, plane_normal).abs() < FACING {
        return false;
    }
    // Nothing between it and the plane; a triangle on the plane hides it.
    let toward = scale(plane_normal, -height.signum());
    let start = add_scaled(middle, toward, CLEAR);
    tree.first_hit(start, toward, height.abs(), |u| u != t)
        .is_none()
}

/// Whether the point lies inside the area: inside its outline and in
/// none of its holes.
fn inside_area(area: &ProfileArea, point: [f64; 2]) -> bool {
    inside(&area.outline, point) && !area.holes.iter().any(|hole| inside(hole, point))
}

/// Whether the point lies inside the closed loop (crossings of a ray to +x).
fn inside(loop_points: &[[f64; 2]], point: [f64; 2]) -> bool {
    if loop_points.len() < 3 {
        return false;
    }
    let mut odd = false;
    let mut j = loop_points.len() - 1;
    for i in 0..loop_points.len() {
        let (a, b) = (loop_points[i], loop_points[j]);
        if (a[1] > point[1]) != (b[1] > point[1]) {
            let x = a[0] + (point[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if point[0] < x {
                odd = !odd;
            }
        }
        j = i;
    }
    odd
}

/// The outlines of the marked areas, each state's apart: polylines along
/// the edges between a marked triangle and one not marked alike (or none),
/// the corners of the triangles joined where they are within a nanometre;
/// a closed outline ends at its first point.
pub fn outlines(mesh: &TriangleMesh, states: &[Option<SupportState>]) -> Vec<Vec<[f64; 3]>> {
    // The corners joined by where they are.
    let mut joined: HashMap<[i64; 3], u32> = HashMap::new();
    let mut points: Vec<[f64; 3]> = Vec::new();
    let index: Vec<u32> = mesh
        .vertices
        .iter()
        .map(|v| {
            let key = v.map(|c| (c * 1e6).round() as i64);
            *joined.entry(key).or_insert_with(|| {
                points.push(*v);
                (points.len() - 1) as u32
            })
        })
        .collect();
    let mut lines = Vec::new();
    for state in [SupportState::Enforcer, SupportState::Blocker] {
        // The marked triangles' edges, as they run round them.
        let mut edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for (t, triangle) in mesh.triangles.iter().enumerate() {
            if states.get(t).copied().flatten() != Some(state) {
                continue;
            }
            let v = triangle.map(|i| index[i as usize]);
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                if a != b {
                    *edges.entry((a, b)).or_default() += 1;
                }
            }
        }
        // Those without a marked triangle on their other side.
        let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &(a, b) in edges.keys() {
            if !edges.contains_key(&(b, a)) {
                next.entry(a).or_default().push(b);
            }
        }
        while let Some(start) = next
            .iter()
            .find(|(_, ends)| !ends.is_empty())
            .map(|(&start, _)| start)
        {
            let mut line = vec![points[start as usize]];
            let mut at = start;
            while let Some(to) = next.get_mut(&at).and_then(Vec::pop) {
                line.push(points[to as usize]);
                at = to;
                if at == start {
                    break;
                }
            }
            if line.len() > 1 {
                lines.push(line);
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box from the origin, `size` along each axis, of two triangles a
    /// side facing outwards (sides -Z, +Z, -Y, +Y, -X, +X), each side a face.
    fn cube(size: f64) -> (TriangleMesh, Vec<u32>) {
        let corner = |i: usize| -> [f64; 3] {
            std::array::from_fn(|axis| if (i >> axis) & 1 == 1 { size } else { 0.0 })
        };
        let quads: [[u32; 4]; 6] = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let mesh = TriangleMesh {
            vertices: (0..8).map(corner).collect(),
            triangles: quads
                .iter()
                .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
                .collect(),
        };
        let faces = (0..12).map(|t| t / 2).collect();
        (mesh, faces)
    }

    fn square(at: [f64; 2], side: f64) -> ProfileArea {
        let [x, y] = at;
        ProfileArea {
            outline: vec![[x, y], [x + side, y], [x + side, y + side], [x, y + side]],
            holes: Vec::new(),
        }
    }

    fn plane_at(z: f64) -> SketchFrame {
        SketchFrame {
            origin: [0.0, 0.0, z],
            ..SketchFrame::XY
        }
    }

    fn marked(marks: &Marks, state: SupportState) -> Vec<usize> {
        (0..marks.states.len())
            .filter(|&t| marks.states[t] == Some(state))
            .collect()
    }

    #[test]
    fn whole_faces_are_marked_and_a_later_region_overrides() {
        let (mesh, faces) = cube(10.0);
        let regions = [
            MarkRegion {
                state: SupportState::Enforcer,
                faces: vec![0, 1],
                profiles: Vec::new(),
            },
            MarkRegion {
                state: SupportState::Blocker,
                faces: vec![1],
                profiles: Vec::new(),
            },
        ];
        let marks = mark(&mesh, &faces, &regions);
        assert_eq!(marked(&marks, SupportState::Enforcer), vec![0, 1]);
        assert_eq!(marked(&marks, SupportState::Blocker), vec![2, 3]);
        assert_eq!(marks.taken, vec![4, 2]);
    }

    #[test]
    fn a_profile_marks_what_its_plane_sees_through_it() {
        let (mesh, faces) = cube(10.0);
        // The bottom's triangles have their middles at (3.3, 6.7) and
        // (6.7, 3.3); a square round the first one, on the plane below the
        // box, sees the bottom only (the top is behind it).
        let profile = |z: f64| ProfilePick {
            frame: plane_at(z),
            areas: vec![square([2.0, 5.0], 3.0)],
        };
        for z in [-5.0, 0.0] {
            let regions = [MarkRegion {
                state: SupportState::Enforcer,
                faces: Vec::new(),
                profiles: vec![profile(z)],
            }];
            let marks = mark(&mesh, &faces, &regions);
            assert_eq!(marked(&marks, SupportState::Enforcer), vec![0], "z {z}");
            assert_eq!(marks.covered, vec![vec![1]]);
        }
        // Above the box it sees the top's triangle over it.
        let regions = [MarkRegion {
            state: SupportState::Blocker,
            faces: Vec::new(),
            profiles: vec![profile(15.0)],
        }];
        let marks = mark(&mesh, &faces, &regions);
        let top = marked(&marks, SupportState::Blocker);
        assert_eq!(top.len(), 1);
        assert_eq!(faces[top[0]], 1);
        // In the middle of the box it sees the bottom and the top, not the
        // sides that stand across it.
        let regions = [MarkRegion {
            state: SupportState::Blocker,
            faces: Vec::new(),
            profiles: vec![ProfilePick {
                frame: plane_at(5.0),
                areas: vec![square([-1.0, -1.0], 12.0)],
            }],
        }];
        let marks = mark(&mesh, &faces, &regions);
        assert_eq!(marked(&marks, SupportState::Blocker), vec![0, 1, 2, 3]);
        // Limited to a face, it takes only that face's.
        let regions = [MarkRegion {
            state: SupportState::Blocker,
            faces: vec![1],
            profiles: vec![ProfilePick {
                frame: plane_at(5.0),
                areas: vec![square([-1.0, -1.0], 12.0)],
            }],
        }];
        let marks = mark(&mesh, &faces, &regions);
        assert_eq!(marked(&marks, SupportState::Blocker), vec![2, 3]);
        // A hole leaves its triangles out; a profile beside the box covers
        // nothing.
        let regions = [MarkRegion {
            state: SupportState::Enforcer,
            faces: Vec::new(),
            profiles: vec![
                ProfilePick {
                    frame: plane_at(-1.0),
                    areas: vec![ProfileArea {
                        holes: vec![square([2.0, 5.0], 3.0).outline],
                        ..square([0.0, 0.0], 10.0)
                    }],
                },
                ProfilePick {
                    frame: plane_at(-1.0),
                    areas: vec![square([20.0, 20.0], 3.0)],
                },
            ],
        }];
        let marks = mark(&mesh, &faces, &regions);
        assert_eq!(marked(&marks, SupportState::Enforcer), vec![1]);
        assert_eq!(marks.covered, vec![vec![1, 0]]);
    }

    #[test]
    fn the_outline_of_a_marked_side_is_its_square() {
        let (mesh, _) = cube(10.0);
        let mut states = vec![None; 12];
        states[0] = Some(SupportState::Enforcer);
        states[1] = Some(SupportState::Enforcer);
        let lines = outlines(&mesh, &states);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].len(), 5, "{lines:?}");
        assert_eq!(lines[0].first(), lines[0].last());
        assert!(lines[0].iter().all(|p| p[2] == 0.0));
        // One triangle of each state: two outlines of three sides.
        states[1] = Some(SupportState::Blocker);
        let lines = outlines(&mesh, &states);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines.iter().all(|l| l.len() == 4));
    }
}
