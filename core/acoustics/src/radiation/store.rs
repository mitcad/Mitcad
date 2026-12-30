// SPDX-License-Identifier: MIT
//! Results as bytes, to be kept with a study and read again: little-endian
//! numbers one after another behind a mark and a version. Pressures are kept
//! as they are, those on a kept surface in single precision.

use super::{FrequencyResult, Method, RadiationResults, SurfaceSolution};
use crate::Complex;
use crate::error::AcousticsError;
use crate::surface::Surface;

const MARK: &[u8; 4] = b"MCRA";
const VERSION: u32 = 1;

/// The results as bytes ([`read_results`]).
pub fn write_results(results: &RadiationResults) -> Vec<u8> {
    let mut out = MARK.to_vec();
    count(&mut out, VERSION as usize);
    out.push(u8::from(results.complete));
    count(&mut out, results.solved.len());
    for one in &results.solved {
        number(&mut out, one.frequency);
        table(&mut out, &one.pressure);
        table(&mut out, &one.load);
        count(&mut out, one.elements);
        out.push(match one.method {
            Method::Auto => 0,
            Method::Direct => 1,
            Method::Iterative => 2,
        });
        count(&mut out, one.device.len());
        out.extend(one.device.as_bytes());
        count(&mut out, one.iterations);
        out.push(u8::from(one.surface.is_some()));
        if let Some(solution) = &one.surface {
            surface(&mut out, solution);
        }
    }
    out
}

fn count(out: &mut Vec<u8>, value: usize) {
    out.extend((value as u32).to_le_bytes());
}

fn number(out: &mut Vec<u8>, value: f64) {
    out.extend(value.to_le_bytes());
}

fn short(out: &mut Vec<u8>, value: f64) {
    out.extend((value as f32).to_le_bytes());
}

/// Rows of the same length.
fn table(out: &mut Vec<u8>, rows: &[Vec<Complex>]) {
    count(out, rows.len());
    count(out, rows.first().map_or(0, Vec::len));
    for value in rows.iter().flatten() {
        number(out, value.re);
        number(out, value.im);
    }
}

fn surface(out: &mut Vec<u8>, solution: &SurfaceSolution) {
    let Surface {
        nodes,
        triangles,
        groups,
    } = &solution.surface;
    count(out, nodes.len());
    nodes.iter().flatten().for_each(|v| number(out, *v));
    count(out, triangles.len());
    for index in triangles.iter().flatten().chain(groups) {
        count(out, *index as usize);
    }
    count(out, solution.pressure.len());
    for value in solution.pressure.iter().chain(&solution.speed).flatten() {
        short(out, value.re);
        short(out, value.im);
    }
}

/// The bytes not read yet.
struct Bytes<'a>(&'a [u8]);

fn damaged<T>(what: &str) -> Result<T, AcousticsError> {
    Err(AcousticsError::Damaged(what.to_owned()))
}

impl<'a> Bytes<'a> {
    /// The next `count` things of `size` bytes each. Nothing is set aside
    /// for more than is there.
    fn take(&mut self, count: usize, size: usize) -> Result<&'a [u8], AcousticsError> {
        let taken = count
            .checked_mul(size)
            .and_then(|bytes| self.0.split_at_checked(bytes));
        match taken {
            Some((taken, rest)) => {
                self.0 = rest;
                Ok(taken)
            }
            None => damaged("they end too early"),
        }
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], AcousticsError> {
        let mut array = [0; N];
        array.copy_from_slice(self.take(1, N)?);
        Ok(array)
    }

    fn count(&mut self) -> Result<usize, AcousticsError> {
        Ok(u32::from_le_bytes(self.array()?) as usize)
    }

    fn number(&mut self) -> Result<f64, AcousticsError> {
        Ok(f64::from_le_bytes(self.array()?))
    }

    fn yes(&mut self) -> Result<bool, AcousticsError> {
        let [byte] = self.array::<1>()?;
        Ok(byte != 0)
    }

    fn numbers(&mut self, count: usize) -> Result<Vec<f64>, AcousticsError> {
        let bytes = self.take(count, 8)?;
        let numbers = bytes.as_chunks::<8>().0.iter();
        Ok(numbers.map(|v| f64::from_le_bytes(*v)).collect())
    }

    fn shorts(&mut self, count: usize) -> Result<Vec<f64>, AcousticsError> {
        let bytes = self.take(count, 4)?;
        let numbers = bytes.as_chunks::<4>().0.iter();
        Ok(numbers.map(|v| f64::from(f32::from_le_bytes(*v))).collect())
    }

    fn table(&mut self) -> Result<Vec<Vec<Complex>>, AcousticsError> {
        let (rows, columns) = (self.count()?, self.count()?);
        if columns == 0 && rows > 1 << 16 {
            return damaged("they have too many sources");
        }
        let mut table = Vec::new();
        for _ in 0..rows {
            table.push(pairs(&self.numbers(2 * columns)?));
        }
        Ok(table)
    }

    fn surface(&mut self) -> Result<SurfaceSolution, AcousticsError> {
        let nodes = self.count()?;
        let nodes = self.numbers(3 * nodes)?;
        let triangles = self.count()?;
        let indices: Vec<u32> = self
            .take(triangles, 16)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| u32::from_le_bytes(*v))
            .collect();
        let (corners, groups) = indices.split_at(3 * triangles);
        let surface = Surface {
            nodes: nodes.as_chunks::<3>().0.to_vec(),
            triangles: corners.as_chunks::<3>().0.to_vec(),
            groups: groups.to_vec(),
        };
        if surface.check().is_err() {
            return damaged("a surface has a triangle that is none");
        }
        let sources = self.count()?;
        let mut rows = || -> Result<Vec<Vec<Complex>>, AcousticsError> {
            let mut rows = Vec::new();
            for _ in 0..sources {
                rows.push(pairs(&self.shorts(2 * triangles)?));
            }
            Ok(rows)
        };
        Ok(SurfaceSolution {
            pressure: rows()?,
            speed: rows()?,
            surface,
        })
    }
}

fn pairs(numbers: &[f64]) -> Vec<Complex> {
    let pairs = numbers.as_chunks::<2>().0.iter();
    pairs.map(|[re, im]| Complex::new(*re, *im)).collect()
}

/// Results from the bytes of [`write_results`]; an error in words when they
/// are not that or not whole.
pub fn read_results(bytes: &[u8]) -> Result<RadiationResults, AcousticsError> {
    let mut bytes = Bytes(bytes);
    if bytes.array::<4>()? != *MARK {
        return damaged("they are not the results of a radiation");
    }
    if bytes.count()? != VERSION as usize {
        return damaged("a newer version of the program wrote them");
    }
    let complete = bytes.yes()?;
    let solved = bytes.count()?;
    let mut results = RadiationResults {
        solved: Vec::new(),
        complete,
    };
    for _ in 0..solved {
        let frequency = bytes.number()?;
        if !(frequency > 0.0 && frequency.is_finite()) {
            return damaged("a frequency is not over zero");
        }
        let pressure = bytes.table()?;
        let load = bytes.table()?;
        let square = load.len() == pressure.len() && load.iter().all(|row| row.len() == load.len());
        if !square {
            return damaged("the sources do not fit each other");
        }
        let elements = bytes.count()?;
        let method = match bytes.array::<1>()? {
            [0] => Method::Auto,
            [1] => Method::Direct,
            [2] => Method::Iterative,
            _ => return damaged("a way of solving is not known"),
        };
        let device = bytes.count()?;
        let device = String::from_utf8_lossy(bytes.take(device, 1)?).into_owned();
        let iterations = bytes.count()?;
        let surface = if bytes.yes()? {
            let solution = bytes.surface()?;
            if solution.pressure.len() != pressure.len() {
                return damaged("the sources do not fit each other");
            }
            Some(solution)
        } else {
            None
        };
        results.solved.push(FrequencyResult {
            frequency,
            pressure,
            load,
            elements,
            method,
            device,
            iterations,
            surface,
        });
    }
    Ok(results)
}
