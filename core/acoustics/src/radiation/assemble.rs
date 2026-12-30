// SPDX-License-Identifier: MIT
//! One frequency's system for one kind of symmetry: the near integrals by
//! rows, kept as what they have more than the kernel at the centroid times
//! the area, and what makes the products of the rest.
//!
//! The rest is one point for each element and image. It is the same for
//! the matrix in memory and for its products on the CPU and the GPU, so the
//! ways differ by rounding alone.

use std::collections::HashMap;

use rayon::prelude::*;

use super::kernel::{Waves, kernels};
use super::mirror::{Image, Part};
use super::near::{NEAR, near, own};
use crate::Complex;
use crate::control::Brake;
use crate::error::AcousticsError;
use crate::vector::{Vector, dot, scale, sub};

/// Which side of the equation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// What stands before the pressure.
    Pressure,
    /// What stands before the speed.
    Speed,
}

impl Side {
    fn place(self) -> usize {
        match self {
            Side::Pressure => 0,
            Side::Speed => 1,
        }
    }
}

/// The near integrals by rows.
pub(super) struct Near {
    start: Vec<usize>,
    columns: Vec<u32>,
    /// Of the pressure and of the speed.
    values: [Vec<Complex>; 2],
}

/// The images of the elements that one kind of symmetry uses, with their
/// signs.
pub(super) struct Sources<'a> {
    pub(super) part: &'a Part,
    pub(super) waves: Waves,
    /// The symmetry planes the sound is odd about, a bit for each.
    pub(super) odd: usize,
}

/// A grid of the centroids, to find the near ones.
struct Grid {
    cell: f64,
    places: HashMap<[i64; 3], Vec<u32>>,
}

impl Grid {
    fn new(centres: &[Vector], cell: f64) -> Self {
        let mut grid = Self {
            cell,
            places: HashMap::new(),
        };
        for (index, centre) in centres.iter().enumerate() {
            let key = grid.key(*centre);
            grid.places.entry(key).or_default().push(index as u32);
        }
        grid
    }

    fn key(&self, p: Vector) -> [i64; 3] {
        p.map(|v| (v / self.cell).floor() as i64)
    }

    /// Calls `visit` with every centroid within a cell of `p`, and some
    /// beyond.
    fn around(&self, p: Vector, visit: &mut dyn FnMut(usize)) {
        let [x, y, z] = self.key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(some) = self.places.get(&[x + dx, y + dy, z + dz]) {
                        some.iter().for_each(|index| visit(*index as usize));
                    }
                }
            }
        }
    }
}

/// A row of the near integrals: the columns with the two sides' values.
type Row = Vec<(u32, [Complex; 2])>;

impl Sources<'_> {
    pub(super) fn count(&self) -> usize {
        self.part.elements.len()
    }

    fn image(&self, image: &Image, element: usize) -> (Vector, Vector) {
        let elements = &self.part.elements;
        (
            image.place(elements.centres[element]),
            image.direction(elements.normals[element]),
        )
    }

    /// The kernel of an image's centroid seen from element `row`, times the
    /// area and the image's sign; nothing from itself.
    pub(super) fn far(&self, image: &Image, row: usize, column: usize) -> [Complex; 2] {
        let elements = &self.part.elements;
        let (y, ny) = self.image(image, column);
        let apart = sub(elements.centres[row], y);
        if dot(apart, apart) == 0.0 {
            return [Complex::new(0.0, 0.0); 2];
        }
        let all = kernels(apart, elements.normals[row], ny, self.waves.k);
        let weight = elements.areas[column] * image.sign(self.odd);
        self.waves.sides(all).map(|side| side * weight)
    }

    /// The whole product before the pressure in double precision, the near
    /// integrals' with it: slow, for a residual that single precision does
    /// not reach.
    pub(super) fn product(
        &self,
        near: &Near,
        x: &[Complex],
        brake: Brake<'_>,
    ) -> Result<Vec<Complex>, AcousticsError> {
        let mut y = vec![Complex::new(0.0, 0.0); self.count()];
        y.par_iter_mut().enumerate().for_each(|(row, sum)| {
            if brake.pressed() {
                return;
            }
            for image in &self.part.images {
                for (column, value) in x.iter().enumerate() {
                    *sum += self.far(image, row, column)[0] * value;
                }
            }
        });
        brake.check()?;
        near.add(Side::Pressure, x, &mut y);
        Ok(y)
    }

    /// Integrates the near elements.
    pub(super) fn near(&self, brake: Brake<'_>) -> Result<Near, AcousticsError> {
        let elements = &self.part.elements;
        let largest = elements.sizes.iter().copied().fold(0.0, f64::max);
        let grid = Grid::new(&elements.centres, NEAR * largest);
        let rows: Vec<Row> = (0..self.count())
            .into_par_iter()
            .map(|row| {
                if brake.pressed() {
                    return Row::new();
                }
                self.near_row(&grid, row)
            })
            .collect();
        brake.check()?;
        let mut start = Vec::with_capacity(rows.len() + 1);
        start.push(0);
        let count: usize = rows.iter().map(Vec::len).sum();
        let mut columns = Vec::with_capacity(count);
        let mut values = [Vec::with_capacity(count), Vec::with_capacity(count)];
        for row in rows {
            for (column, [pressure, speed]) in row {
                columns.push(column);
                values[0].push(pressure);
                values[1].push(speed);
            }
            start.push(columns.len());
        }
        Ok(Near {
            start,
            columns,
            values,
        })
    }

    fn near_row(&self, grid: &Grid, row: usize) -> Row {
        let elements = &self.part.elements;
        let (x, nx) = (elements.centres[row], elements.normals[row]);
        let k = self.waves.k;
        let half = Complex::new(0.5, 0.0);
        let mut found = Row::new();
        for (index, image) in self.part.images.iter().enumerate() {
            // An image's image is the element itself, so the way from x to
            // the image is that from x's image to the element.
            let looked = image.place(x);
            grid.around(looked, &mut |column| {
                let apart = sub(looked, elements.centres[column]);
                let limit = NEAR * elements.sizes[column];
                if dot(apart, apart) >= limit * limit {
                    return;
                }
                if index == 0 && column == row {
                    let all = own(x, &elements.corners[row], nx, k);
                    let [pressure, speed] = self.waves.sides(all);
                    let free = [pressure - half, speed + self.waves.alpha() * half];
                    found.push((column as u32, free));
                    return;
                }
                let corners = image.corners(&elements.corners[column]);
                let ny = image.direction(elements.normals[column]);
                let all = near(x, nx, &corners, ny, k);
                let sign = image.sign(self.odd);
                let far = self.far(image, row, column);
                let sides = self.waves.sides(all);
                let more = [sides[0] * sign - far[0], sides[1] * sign - far[1]];
                found.push((column as u32, more));
            });
        }
        found
    }
}

impl Near {
    /// Adds the near integrals' product with `x`.
    pub(super) fn add(&self, side: Side, x: &[Complex], y: &mut [Complex]) {
        let values = &self.values[side.place()];
        y.par_iter_mut().enumerate().for_each(|(row, sum)| {
            for entry in self.start[row]..self.start[row + 1] {
                *sum += values[entry] * x[self.columns[entry] as usize];
            }
        });
    }

    /// Calls `visit` with the entries of a row before the pressure.
    pub(super) fn row(&self, row: usize, visit: &mut dyn FnMut(usize, Complex)) {
        for entry in self.start[row]..self.start[row + 1] {
            visit(self.columns[entry] as usize, self.values[0][entry]);
        }
    }
}

/// The products of the kernel at the centroids with a vector: the CPU's or
/// the GPU's.
pub(super) trait Far: Send {
    /// The product, stopped when the control says so.
    fn product(
        &mut self,
        side: Side,
        x: &[Complex],
        brake: Brake<'_>,
    ) -> Result<Vec<Complex>, AcousticsError>;

    /// On what, for the results.
    fn device(&self) -> String;
}

/// The images' centroids and normals in single precision, for the lanes and
/// the GPU: about the middle of the box, so that few digits are lost.
pub(super) struct Flat {
    /// By image, then by element: x, y, z, the area times the sign.
    pub(super) places: Vec<[f32; 4]>,
    /// The normals; the last number is not used.
    pub(super) normals: Vec<[f32; 4]>,
    pub(super) count: usize,
}

impl Flat {
    pub(super) fn new(sources: &Sources<'_>) -> Self {
        let elements = &sources.part.elements;
        let (low, high) = elements.bounds();
        let middle = scale(crate::vector::add(low, high), 0.5);
        let count = elements.len();
        let mut places = Vec::with_capacity(count * sources.part.images.len());
        let mut normals = Vec::with_capacity(places.capacity());
        for image in &sources.part.images {
            let sign = image.sign(sources.odd);
            for element in 0..count {
                let (y, ny) = sources.image(image, element);
                let [x, y, z] = sub(y, middle).map(|v| v as f32);
                places.push([x, y, z, (elements.areas[element] * sign) as f32]);
                let [x, y, z] = ny.map(|v| v as f32);
                normals.push([x, y, z, 0.0]);
            }
        }
        Self {
            places,
            normals,
            count,
        }
    }
}
