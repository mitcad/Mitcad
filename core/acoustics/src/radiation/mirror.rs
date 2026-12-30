// SPDX-License-Identifier: MIT
//! Mirrors: floors, and the planes of symmetry by which half or a quarter
//! of the box is solved.

use std::collections::HashMap;

use super::elements::Elements;
use super::{Plane, Symmetry};
use crate::Complex;
use crate::error::{AcousticsError, setup};
use crate::surface::{Finder, Surface};
use crate::vector::{Vector, add, dot, length, scale, sub, unit};

/// One way through the mirrors.
#[derive(Clone, Debug)]
pub(super) struct Image {
    /// The planes it goes through, one after another; they stand square to
    /// each other, so their order does not matter.
    planes: Vec<Plane>,
    /// Which of the symmetry planes it goes through, a bit for each.
    pub(super) symmetries: usize,
    /// Whether it goes through no floor.
    pub(super) above: bool,
}

impl Image {
    pub(super) fn place(&self, p: Vector) -> Vector {
        self.planes.iter().fold(p, |p, plane| {
            let off = dot(sub(p, plane.point), plane.normal);
            sub(p, scale(plane.normal, 2.0 * off))
        })
    }

    pub(super) fn direction(&self, d: Vector) -> Vector {
        self.planes.iter().fold(d, |d, plane| {
            sub(d, scale(plane.normal, 2.0 * dot(d, plane.normal)))
        })
    }

    /// The corners of a triangle's image, turned so that its normal is the
    /// normal's image.
    pub(super) fn corners(&self, corners: &[Vector; 3]) -> [Vector; 3] {
        let [a, b, c] = corners.map(|corner| self.place(corner));
        if self.planes.len() % 2 == 1 {
            [a, c, b]
        } else {
            [a, b, c]
        }
    }

    /// Its sign for a sound that is odd about the symmetry planes whose
    /// bits are set in `odd`.
    pub(super) fn sign(&self, odd: usize) -> f64 {
        if (self.symmetries & odd).count_ones() % 2 == 1 {
            -1.0
        } else {
            1.0
        }
    }
}

/// The part of the box that is solved, with its mirrors.
pub(super) struct Part {
    pub(super) elements: Elements,
    /// The box itself first.
    pub(super) images: Vec<Image>,
    /// How many symmetry planes there are.
    pub(super) symmetries: usize,
    /// For each image through symmetry planes alone, by its bits: the
    /// triangle of the whole surface each element's image lies on.
    pub(super) whole: Vec<Vec<u32>>,
}

/// A plane with a direction of length 1.
fn good(plane: &Plane) -> Result<Plane, AcousticsError> {
    match unit(plane.normal) {
        Some(normal) => Ok(Plane { normal, ..*plane }),
        None => setup("a wall, a floor or a plane of symmetry needs a direction"),
    }
}

impl Part {
    pub(super) fn new(
        surface: &Surface,
        floors: &[Plane],
        symmetry: &Symmetry,
    ) -> Result<Self, AcousticsError> {
        let floors: Vec<Plane> = floors.iter().map(good).collect::<Result<_, _>>()?;
        let finder = Finder::new(&surface.nodes, &surface.triangles);
        let elements = Elements::of(surface);
        let (low, high) = elements.bounds();
        let size = length(sub(high, low));
        let tiny = 1e-6 * size;
        for floor in &floors {
            let under = |p: &Vector| dot(sub(*p, floor.point), floor.normal) < -1e-4 * size;
            if surface.nodes.iter().any(under) {
                return setup("the loudspeaker reaches through the wall or floor it stands at");
            }
        }
        let planes = match symmetry {
            Symmetry::None => Vec::new(),
            Symmetry::Planes(planes) => planes.iter().map(good).collect::<Result<_, _>>()?,
            Symmetry::Find => found(surface, &elements, &finder, &floors),
        };
        let all: Vec<Plane> = planes.iter().chain(&floors).copied().collect();
        let square =
            |one: usize, other: usize| dot(all[one].normal, all[other].normal).abs() < 1e-9;
        for one in 0..all.len() {
            if (0..one).any(|other| !square(one, other)) {
                return setup(
                    "walls, floors and planes of symmetry must stand square to each other",
                );
            }
        }
        let images: Vec<Image> = (0..1usize << all.len())
            .map(|bits| Image {
                planes: (0..all.len())
                    .filter(|plane| (bits >> plane) & 1 == 1)
                    .map(|plane| all[plane])
                    .collect(),
                symmetries: bits & ((1 << planes.len()) - 1),
                above: (bits >> planes.len()) == 0,
            })
            .collect();
        let mut part = Elements::default();
        for corners in &elements.corners {
            let mut piece: Vec<Vector> = corners.to_vec();
            for plane in &planes {
                piece = cut(&piece, plane, tiny);
            }
            // A face on the floor pushes no air.
            let on = |floor: &Plane| {
                let off = |p: &Vector| dot(sub(*p, floor.point), floor.normal).abs();
                piece.iter().all(|p| off(p) < 1e-4 * size)
            };
            if piece.len() < 3 || floors.iter().any(on) {
                continue;
            }
            for next in 1..piece.len() - 1 {
                let corners = [piece[0], piece[next], piece[next + 1]];
                let double = length(crate::vector::cross(
                    sub(corners[1], corners[0]),
                    sub(corners[2], corners[0]),
                ));
                if double > tiny * tiny {
                    part.push(corners);
                }
            }
        }
        if part.len() == 0 {
            return setup("the loudspeaker has no face on the solved side of its symmetry");
        }
        let mut whole = vec![Vec::new(); 1 << planes.len()];
        for image in images.iter().filter(|image| image.above) {
            whole[image.symmetries] = part
                .centres
                .iter()
                .map(|centre| {
                    let nearest = finder.nearest(image.place(*centre));
                    nearest.map_or(0, |found| found.triangle as u32)
                })
                .collect();
        }
        Ok(Self {
            elements: part,
            images,
            symmetries: planes.len(),
            whole,
        })
    }

    /// The part of a source's speed that is odd about the planes in `odd`
    /// and even about the others, on each element, from its speed on each
    /// triangle of the whole surface.
    pub(super) fn split(&self, speed: &[Complex], odd: usize) -> Vec<Complex> {
        let share = 1.0 / self.whole.len() as f64;
        (0..self.elements.len())
            .map(|element| {
                let sides = self.whole.iter().enumerate().map(|(bits, triangles)| {
                    let turned = (bits & odd).count_ones() % 2 == 1;
                    let sign = if turned { -share } else { share };
                    speed[triangles[element] as usize] * sign
                });
                sides.sum()
            })
            .collect()
    }
}

/// The part of a flat piece on a plane's side.
fn cut(piece: &[Vector], plane: &Plane, tiny: f64) -> Vec<Vector> {
    let height = |p: Vector| {
        let height = dot(sub(p, plane.point), plane.normal);
        // On the plane within rounding: no sliver is cut off.
        if height.abs() < tiny { 0.0 } else { height }
    };
    let mut kept = Vec::with_capacity(piece.len() + 1);
    if piece.iter().all(|p| height(*p) <= 0.0) {
        return kept;
    }
    for (index, a) in piece.iter().enumerate() {
        let b = piece[(index + 1) % piece.len()];
        let (ha, hb) = (height(*a), height(b));
        if ha >= 0.0 {
            kept.push(*a);
        }
        if ha * hb < 0.0 {
            kept.push(add(*a, scale(sub(b, *a), ha / (ha - hb))));
        }
    }
    kept
}

/// The axes' planes through the middle of the box that its outside is alike
/// about, at most two, square to the floors. The groups may differ: every
/// source is split into its even and its odd part. But the mesh has to have
/// each source's area on the other side too: a port in one side of the box
/// alone would be told there by the few elements whose middles lie in its
/// image, and push too much or too little air.
fn found(
    surface: &Surface,
    elements: &Elements,
    finder: &Finder<'_>,
    floors: &[Plane],
) -> Vec<Plane> {
    let (low, high) = elements.bounds();
    let middle = scale(add(low, high), 0.5);
    let size = length(sub(high, low));
    let mut planes = Vec::new();
    for axis in 0..3 {
        let mut normal = [0.0; 3];
        normal[axis] = 1.0;
        let plane = Plane {
            point: middle,
            normal,
        };
        if floors
            .iter()
            .any(|floor| dot(floor.normal, normal).abs() > 1e-9)
        {
            continue;
        }
        let mirror = Image {
            planes: vec![plane],
            symmetries: 1,
            above: true,
        };
        let alike = (0..surface.triangles.len()).all(|triangle| {
            let turned = mirror.direction(elements.normals[triangle]);
            let places = [elements.centres[triangle]];
            let near = places
                .iter()
                .chain(&elements.corners[triangle])
                .all(|place| {
                    let nearest = finder.nearest(mirror.place(*place));
                    nearest.is_some_and(|at| at.distance < 1e-3 * size)
                });
            near && finder
                .nearest(mirror.place(elements.centres[triangle]))
                .is_some_and(|at| dot(elements.normals[at.triangle], turned) > 0.95)
        });
        let same_areas = || {
            // By group: its area, and that of the elements whose image it is.
            let mut areas: HashMap<u32, [f64; 2]> = HashMap::new();
            for triangle in 0..surface.triangles.len() {
                let image = finder
                    .nearest(mirror.place(elements.centres[triangle]))
                    .map_or(triangle, |at| at.triangle);
                let own = elements.areas[triangle];
                areas.entry(surface.groups[triangle]).or_default()[0] += own;
                areas.entry(surface.groups[image]).or_default()[1] += own;
            }
            areas
                .values()
                .all(|[own, seen]| (own - seen).abs() <= 0.01 * own)
        };
        if alike && same_areas() {
            planes.push(plane);
        }
        if planes.len() == 2 {
            break;
        }
    }
    planes
}
