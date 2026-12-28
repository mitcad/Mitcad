// SPDX-License-Identifier: MIT
//! Results as a binary file for the model's results cache: the magic, the
//! format's version, the key of the inputs, then the parts in order.
//! Numbers little endian, counts as `u64`; reading checks every count
//! against the bytes left, so a damaged or cut file is refused in words.

use mitcad_airfoil::Air;
use mitcad_vec3::Vec3;
use mitcad_voxel::VoxelGrid;

use crate::error::FlowError;
use crate::field::{Cell, Field, FieldBox};
use crate::forces::{Reading, Summary, Track};
use crate::problem::{Frame, Numbers};
use crate::results::{Ended, Results};
use crate::surface::Surface;

const MAGIC: &[u8; 10] = b"MITCADFLOW";
/// The format's version; a file of another is not read.
pub const VERSION: u32 = 2;

/// The results' file.
pub fn encode(key: &str, results: &Results) -> Vec<u8> {
    let mut out = Writer(Vec::with_capacity(16 * results.field.cells() + (1 << 20)));
    out.0.extend_from_slice(MAGIC);
    out.0.extend_from_slice(&VERSION.to_le_bytes());
    out.text(key);
    out.vec(results.frame.origin);
    results.frame.axes.iter().for_each(|a| out.vec(*a));
    let n = &results.numbers;
    out.numbers(&[
        n.length,
        n.frontal_area,
        n.reynolds,
        n.mach,
        n.cells_across,
        n.cell_size,
    ]);
    out.flag(n.checked);
    out.maybe(n.thin.map(f64::from));
    out.vec(results.low);
    out.vec(results.high);
    out.number(results.speed);
    let air = &results.fluid;
    out.numbers(&[air.density, air.viscosity, air.sound]);
    out.maybe(results.ground);
    out.text(&results.device);
    out.numbers(&[results.seconds, results.travel]);
    out.0.push(match results.ended {
        Ended::Settled => 0,
        Ended::Longest => 1,
        Ended::Stopped => 2,
        Ended::Running => 3,
    });
    out.count(results.track.readings.len());
    for r in &results.track.readings {
        out.number(r.travel);
        out.vec(r.force);
        out.vec(r.torque);
    }
    let s = &results.summary;
    out.vec(s.force);
    out.vec(s.torque);
    out.count(s.windows.len());
    s.windows.iter().for_each(|w| out.vec(*w));
    out.maybe(s.spread);
    out.flag(s.settled);
    out.vec(s.most);
    out.number(s.across);
    out.maybe(s.shedding);
    out.flag(s.swings);
    out.count(results.field.boxes.len());
    for b in &results.field.boxes {
        out.vec(b.grid.origin);
        out.number(b.grid.size);
        b.grid.cells.iter().for_each(|c| out.count(*c));
        for cells in [&b.mean, &b.last] {
            for value in cells.iter().flatten() {
                out.0.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
    let surface = &results.surface;
    out.count(surface.points.len());
    for v in surface.points.iter().chain(&surface.normals).flatten() {
        out.0.extend_from_slice(&(*v as f32).to_le_bytes());
    }
    out.count(surface.triangles.len());
    for v in surface.triangles.iter().flatten().chain(&surface.bodies) {
        out.0.extend_from_slice(&v.to_le_bytes());
    }
    out.0
}

/// The key and the results of a file.
pub fn decode(bytes: &[u8]) -> Result<(String, Results), FlowError> {
    let mut read = Reader(bytes);
    if read.take(MAGIC.len())? != MAGIC {
        return Err(damaged("it is not an external flow's results file"));
    }
    let version = read.u32()?;
    if version != VERSION {
        return Err(damaged(&format!(
            "it is of version {version}, this MitCad reads version {VERSION}"
        )));
    }
    let key = read.text()?;
    let frame = Frame {
        origin: read.vec()?,
        axes: [read.vec()?, read.vec()?, read.vec()?],
    };
    let numbers = Numbers {
        length: read.number()?,
        frontal_area: read.number()?,
        reynolds: read.number()?,
        mach: read.number()?,
        cells_across: read.number()?,
        cell_size: read.number()?,
        checked: read.flag()?,
        thin: read.maybe()?.map(|body| body as u32),
    };
    let (low, high) = (read.vec()?, read.vec()?);
    let speed = read.number()?;
    let fluid = Air {
        density: read.number()?,
        viscosity: read.number()?,
        sound: read.number()?,
    };
    let ground = read.maybe()?;
    let device = read.text()?;
    let (seconds, travel) = (read.number()?, read.number()?);
    let ended = match read.byte()? {
        0 => Ended::Settled,
        1 => Ended::Longest,
        2 => Ended::Stopped,
        3 => Ended::Running,
        other => return Err(damaged(&format!("it ended in an unknown way ({other})"))),
    };
    let count = read.count(56)?;
    let readings = (0..count)
        .map(|_| {
            Ok(Reading {
                travel: read.number()?,
                force: read.vec()?,
                torque: read.vec()?,
            })
        })
        .collect::<Result<_, FlowError>>()?;
    let (force, torque) = (read.vec()?, read.vec()?);
    let count = read.count(24)?;
    let windows = (0..count).map(|_| read.vec()).collect::<Result<_, _>>()?;
    let summary = Summary {
        force,
        torque,
        windows,
        spread: read.maybe()?,
        settled: read.flag()?,
        most: read.vec()?,
        across: read.number()?,
        shedding: read.maybe()?,
        swings: read.flag()?,
    };
    let count = read.count(56)?;
    let mut boxes = Vec::with_capacity(count);
    for _ in 0..count {
        let origin = read.vec()?;
        let size = read.number()?;
        let cells = [read.count(1)?, read.count(1)?, read.count(1)?];
        let total = cells
            .iter()
            .try_fold(1usize, |n, c| n.checked_mul(*c))
            .and_then(|n| n.checked_mul(8))
            .filter(|n| *n <= read.0.len() / 2)
            .ok_or_else(|| damaged("it ends too early"))?;
        let mut flow = || -> Result<Vec<Cell>, FlowError> {
            Ok(read
                .take(total)?
                .as_chunks::<8>()
                .0
                .iter()
                .map(|c| [0, 2, 4, 6].map(|k| i16::from_le_bytes([c[k], c[k + 1]])))
                .collect())
        };
        boxes.push(FieldBox {
            grid: VoxelGrid {
                origin,
                size,
                cells,
            },
            mean: flow()?,
            last: flow()?,
        });
    }
    let count = read.count(24)?;
    let points = read.singles(count)?;
    let normals = read.singles(count)?;
    let triangles_count = read.count(16)?;
    let mut triangles = Vec::with_capacity(triangles_count);
    for _ in 0..triangles_count {
        let triangle = [read.u32()?, read.u32()?, read.u32()?];
        if triangle.iter().any(|i| *i as usize >= points.len()) {
            return Err(damaged("a triangle names a point it does not have"));
        }
        triangles.push(triangle);
    }
    let bodies = (0..triangles_count)
        .map(|_| read.u32())
        .collect::<Result<_, _>>()?;
    if !read.0.is_empty() {
        return Err(damaged("it goes on after its end"));
    }
    Ok((
        key,
        Results {
            frame,
            numbers,
            low,
            high,
            speed,
            fluid,
            ground,
            device,
            seconds,
            travel,
            ended,
            track: Track { readings },
            summary,
            field: Field { boxes },
            surface: Surface {
                points,
                normals,
                triangles,
                bodies,
            },
        },
    ))
}

pub(crate) fn damaged(why: &str) -> FlowError {
    FlowError::Damaged(why.to_owned())
}

pub(crate) struct Writer(pub Vec<u8>);

impl Writer {
    pub fn number(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }

    pub fn numbers(&mut self, values: &[f64]) {
        values.iter().for_each(|v| self.number(*v));
    }

    fn vec(&mut self, v: Vec3) {
        self.numbers(&v);
    }

    pub fn count(&mut self, n: usize) {
        self.0.extend_from_slice(&(n as u64).to_le_bytes());
    }

    pub fn flag(&mut self, v: bool) {
        self.0.push(u8::from(v));
    }

    pub fn maybe(&mut self, v: Option<f64>) {
        self.flag(v.is_some());
        self.number(v.unwrap_or(0.0));
    }

    fn text(&mut self, text: &str) {
        self.count(text.len());
        self.0.extend_from_slice(text.as_bytes());
    }
}

pub(crate) struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], FlowError> {
        let (taken, rest) = self
            .0
            .split_at_checked(n)
            .ok_or_else(|| damaged("it ends too early"))?;
        self.0 = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], FlowError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn byte(&mut self) -> Result<u8, FlowError> {
        Ok(self.array::<1>()?[0])
    }

    pub fn flag(&mut self) -> Result<bool, FlowError> {
        Ok(self.byte()? != 0)
    }

    pub fn u32(&mut self) -> Result<u32, FlowError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn number(&mut self) -> Result<f64, FlowError> {
        Ok(f64::from_le_bytes(self.array()?))
    }

    fn vec(&mut self) -> Result<Vec3, FlowError> {
        Ok([self.number()?, self.number()?, self.number()?])
    }

    pub fn maybe(&mut self) -> Result<Option<f64>, FlowError> {
        let some = self.flag()?;
        let value = self.number()?;
        Ok(some.then_some(value))
    }

    /// A count of things of at least `size` bytes each.
    pub fn count(&mut self, size: usize) -> Result<usize, FlowError> {
        let count = u64::from_le_bytes(self.array()?);
        usize::try_from(count)
            .ok()
            .filter(|n| n.checked_mul(size).is_some_and(|b| b <= self.0.len()))
            .ok_or_else(|| damaged("it ends too early"))
    }

    fn text(&mut self) -> Result<String, FlowError> {
        let count = self.count(1)?;
        String::from_utf8(self.take(count)?.to_vec()).map_err(|_| damaged("a text is not UTF-8"))
    }

    fn singles(&mut self, count: usize) -> Result<Vec<Vec3>, FlowError> {
        Ok(self
            .take(12 * count)?
            .as_chunks::<12>()
            .0
            .iter()
            .map(|c| {
                [0, 4, 8]
                    .map(|k| f64::from(f32::from_le_bytes([c[k], c[k + 1], c[k + 2], c[k + 3]])))
            })
            .collect())
    }
}
