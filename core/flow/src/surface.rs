// SPDX-License-Identifier: MIT
//! The bodies' surface as the results show the pressure on it: their
//! triangles split until none is much longer than two cells, and the
//! pressure of the air one cell off it.

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};

use crate::field::{At, Field, When};

/// The longest edge, in the finest cells.
const EDGE: f64 = 2.0;
/// The most triangles: a body needing more keeps longer edges.
const MOST_TRIANGLES: usize = 1_500_000;

/// A surface in the tunnel's coordinates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub points: Vec<Vec3>,
    /// Outwards at each point.
    pub normals: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// Each triangle's body.
    pub bodies: Vec<u32>,
}

impl Surface {
    /// The bodies' surface for cells of `cell`.
    pub fn of(bodies: &[Vec<[Vec3; 3]>], cell: f64) -> Self {
        let mut points: Vec<Vec3> = Vec::new();
        let mut triangles = Vec::new();
        let mut owners = Vec::new();
        for (body, surface) in bodies.iter().enumerate() {
            let mut known: HashMap<[u64; 3], u32> = HashMap::new();
            for triangle in surface {
                let corners = triangle.map(|p| {
                    // The kernel's meshes repeat a shared corner exactly.
                    let key = p.map(|v| (v + 0.0).to_bits());
                    *known.entry(key).or_insert_with(|| {
                        points.push(p);
                        points.len() as u32 - 1
                    })
                });
                if corners[0] != corners[1] && corners[1] != corners[2] && corners[2] != corners[0]
                {
                    triangles.push(corners);
                    owners.push(body as u32);
                }
            }
        }
        split(&mut points, &mut triangles, &mut owners, EDGE * cell);
        let mut normals = vec![[0.0; 3]; points.len()];
        for t in &triangles {
            let [a, b, c] = t.map(|i| points[i as usize]);
            let area = v3::cross(v3::sub(b, a), v3::sub(c, a));
            for i in t {
                normals[*i as usize] = v3::add(normals[*i as usize], area);
            }
        }
        Self {
            normals: normals
                .into_iter()
                .map(|n| v3::unit(n).unwrap_or([0.0; 3]))
                .collect(),
            points,
            triangles,
            bodies: owners,
        }
    }

    /// Its points and normals as the results' file keeps them ([`crate::store`]):
    /// in single precision. Results made with them equal those read back.
    pub(crate) fn into_stored(mut self) -> Self {
        for v in self.points.iter_mut().chain(&mut self.normals).flatten() {
            *v = f64::from(*v as f32);
        }
        self
    }

    /// The flow beside each point; none where the cells there hold no air (a
    /// gap narrower than they are).
    pub fn beside(&self, field: &Field, when: When) -> Vec<Option<At>> {
        self.points
            .iter()
            .zip(&self.normals)
            .map(|(p, n)| {
                let cell = field.cell_size(*p);
                [1.0, 1.5, 2.0].iter().find_map(|away| {
                    let beside = v3::add_scaled(*p, *n, away * cell);
                    field.at(beside, when)
                })
            })
            .collect()
    }
}

/// Splits every edge longer than `most` at its middle, over and over. An
/// edge is split by its length alone, so neighbouring triangles stay
/// joined.
fn split(points: &mut Vec<Vec3>, triangles: &mut Vec<[u32; 3]>, owners: &mut Vec<u32>, most: f64) {
    loop {
        let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
        let mut middle = |a: u32, b: u32| -> Option<u32> {
            let (pa, pb) = (points[a as usize], points[b as usize]);
            if v3::distance(pa, pb) <= most {
                return None;
            }
            Some(*middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                points.push(v3::scale(v3::add(pa, pb), 0.5));
                points.len() as u32 - 1
            }))
        };
        let mut next = Vec::with_capacity(triangles.len());
        let mut next_owners = Vec::with_capacity(triangles.len());
        let mut any = false;
        for (t, owner) in triangles.iter().zip(owners.iter()) {
            let cut = [middle(t[0], t[1]), middle(t[1], t[2]), middle(t[2], t[0])];
            let before = next.len();
            match cut {
                [None, None, None] => next.push(*t),
                [Some(a), Some(b), Some(c)] => {
                    next.extend([[t[0], a, c], [a, t[1], b], [c, b, t[2]], [a, b, c]])
                }
                _ => {
                    // Turned so that the first edge is cut, and the last is
                    // not.
                    let k = (0..3)
                        .find(|k| cut[*k].is_some() && cut[(*k + 2) % 3].is_none())
                        .unwrap_or(0);
                    let [p, q, r] = [t[k], t[(k + 1) % 3], t[(k + 2) % 3]];
                    match (cut[k], cut[(k + 1) % 3]) {
                        (Some(a), Some(b)) => next.extend([[p, a, b], [a, q, b], [p, b, r]]),
                        (Some(a), None) => next.extend([[p, a, r], [a, q, r]]),
                        _ => next.push(*t),
                    }
                }
            }
            any |= next.len() > before + 1;
            next_owners.resize(next.len(), *owner);
        }
        if !any {
            return;
        }
        *triangles = next;
        *owners = next_owners;
        if triangles.len() > MOST_TRIANGLES {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn cube(side: f64) -> Vec<[Vec3; 3]> {
        let h = 0.5 * side;
        let mut out = Vec::new();
        for d in 0..3 {
            for sign in [-1.0, 1.0] {
                let at = |u: f64, v: f64| {
                    let mut p = [0.0; 3];
                    p[d] = sign * h;
                    p[(d + 1) % 3] = sign * u * h;
                    p[(d + 2) % 3] = v * h;
                    p
                };
                let [a, b, c, e] = [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)];
                out.extend([[a, b, c], [a, c, e]]);
            }
        }
        out
    }

    #[test]
    fn a_split_surface_stays_closed_and_keeps_its_area() {
        let surface = Surface::of(&[cube(10.0)], 0.7);
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        let mut area = 0.0;
        for t in &surface.triangles {
            let [a, b, c] = t.map(|i| surface.points[i as usize]);
            area += 0.5 * v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a)));
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                assert!(
                    v3::distance(surface.points[a as usize], surface.points[b as usize])
                        <= 1.4 + 1e-9
                );
                *edges.entry((a, b)).or_default() += 1;
            }
        }
        assert!((area - 600.0).abs() < 1e-9);
        assert!(
            edges
                .iter()
                .all(|((a, b), n)| *n == 1 && edges.get(&(*b, *a)) == Some(&1))
        );
        assert_eq!(surface.bodies.len(), surface.triangles.len());
    }

    #[test]
    fn the_pressure_is_read_beside_the_surface() {
        let half = 2.5;
        let field = crate::field::tests::of(20, 0.5, |p| {
            (!p.iter().all(|v| v.abs() < half)).then_some(([0.0; 3], 0.1 * p[0]))
        });
        let surface = Surface::of(&[cube(2.0 * half)], 0.5);
        for (p, value) in surface
            .points
            .iter()
            .zip(surface.beside(&field, When::Mean))
        {
            let value = value.expect("air beside the cube").pressure;
            assert!((value - 0.1 * p[0]).abs() < 0.06, "{p:?} {value}");
        }
    }
}
