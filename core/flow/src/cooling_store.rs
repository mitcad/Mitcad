// SPDX-License-Identifier: MIT
//! A cooling's results as a file for the model's results cache (mitcad#6431):
//! the airflow's file ([`crate::store`]) with the heat after it.

use crate::cooling::{BodyHeat, CoolingNumbers};
use crate::cooling_results::{BodyResult, CoolingResults, FaceResult, HeatReading, OpeningResult};
use crate::error::FlowError;
use crate::store::{self, Reader, Writer, damaged};

const MAGIC: &[u8; 10] = b"MITCADHEAT";
/// The format's version; a file of another is not read.
pub const VERSION: u32 = 1;

/// The results' file.
pub fn encode(key: &str, results: &CoolingResults) -> Vec<u8> {
    let flow = store::encode(key, &results.flow);
    let mut out = Writer(Vec::with_capacity(2 * flow.len()));
    out.0.extend_from_slice(MAGIC);
    out.0.extend_from_slice(&VERSION.to_le_bytes());
    out.count(flow.len());
    out.0.extend_from_slice(&flow);
    let n = &results.numbers;
    out.numbers(&[
        n.length,
        n.height,
        n.cells_across,
        n.cell_size,
        n.area,
        n.power,
        n.expected,
        n.speed,
    ]);
    out.maybe(n.thin.map(f64::from));
    out.flag(n.narrow);
    out.number(results.ambient);
    out.flag(results.windy);
    out.number(results.rayleigh);
    out.count(results.bodies.len());
    for b in &results.bodies {
        let (kind, value) = match b.heat {
            BodyHeat::None => (0u32, 0.0),
            BodyHeat::Power(power) => (1, power),
            BodyHeat::Held(held) => (2, held),
        };
        out.0.extend_from_slice(&kind.to_le_bytes());
        out.numbers(&[
            value, b.mean, b.highest, b.power, b.air, b.radiated, b.touching,
        ]);
    }
    out.count(results.faces.len());
    for f in &results.faces {
        out.0.extend_from_slice(&f.body.to_le_bytes());
        out.0.extend_from_slice(&f.face.to_le_bytes());
        out.numbers(&[f.area, f.mean, f.air, f.radiated]);
    }
    out.count(results.openings.len());
    for o in &results.openings {
        out.flag(o.fan);
        out.numbers(&[o.flow, o.pressure]);
    }
    out.count(results.history.len());
    for r in &results.history {
        out.numbers(&[r.travel, r.highest, r.air, r.radiated]);
    }
    out.number(results.balance);
    out.maybe(results.change);
    out.number(results.count);
    out.count(results.warmth.len());
    for cells in &results.warmth {
        out.count(cells.len());
        for value in cells {
            out.0.extend_from_slice(&value.to_le_bytes());
        }
    }
    out.count(results.surface.len());
    for value in &results.surface {
        out.0.extend_from_slice(&value.to_le_bytes());
    }
    out.0
}

/// The key and the results of a file.
pub fn decode(bytes: &[u8]) -> Result<(String, CoolingResults), FlowError> {
    let mut read = Reader(bytes);
    if read.take(MAGIC.len())? != MAGIC {
        return Err(damaged("it is not a cooling's results file"));
    }
    let version = read.u32()?;
    if version != VERSION {
        return Err(damaged(&format!(
            "it is of version {version}, this MitCad reads version {VERSION}"
        )));
    }
    let length = read.count(1)?;
    let (key, flow) = store::decode(read.take(length)?)?;
    let numbers = CoolingNumbers {
        length: read.number()?,
        height: read.number()?,
        cells_across: read.number()?,
        cell_size: read.number()?,
        area: read.number()?,
        power: read.number()?,
        expected: read.number()?,
        speed: read.number()?,
        thin: read.maybe()?.map(|body| body as u32),
        narrow: read.flag()?,
    };
    let ambient = read.number()?;
    let windy = read.flag()?;
    let rayleigh = read.number()?;
    let count = read.count(60)?;
    let bodies = (0..count)
        .map(|_| {
            let kind = read.u32()?;
            let value = read.number()?;
            Ok(BodyResult {
                heat: match kind {
                    0 => BodyHeat::None,
                    1 => BodyHeat::Power(value),
                    2 => BodyHeat::Held(value),
                    _ => return Err(damaged("a body is heated in an unknown way")),
                },
                mean: read.number()?,
                highest: read.number()?,
                power: read.number()?,
                air: read.number()?,
                radiated: read.number()?,
                touching: read.number()?,
            })
        })
        .collect::<Result<Vec<_>, FlowError>>()?;
    let count = read.count(40)?;
    let faces = (0..count)
        .map(|_| {
            Ok(FaceResult {
                body: read.u32()?,
                face: read.u32()?,
                area: read.number()?,
                mean: read.number()?,
                air: read.number()?,
                radiated: read.number()?,
            })
        })
        .collect::<Result<Vec<_>, FlowError>>()?;
    let count = read.count(17)?;
    let openings = (0..count)
        .map(|_| {
            Ok(OpeningResult {
                fan: read.flag()?,
                flow: read.number()?,
                pressure: read.number()?,
            })
        })
        .collect::<Result<Vec<_>, FlowError>>()?;
    let count = read.count(32)?;
    let history = (0..count)
        .map(|_| {
            Ok(HeatReading {
                travel: read.number()?,
                highest: read.number()?,
                air: read.number()?,
                radiated: read.number()?,
            })
        })
        .collect::<Result<Vec<_>, FlowError>>()?;
    let balance = read.number()?;
    let change = read.maybe()?;
    let count = read.number()?;
    let boxes = read.count(8)?;
    let mut warmth = Vec::with_capacity(boxes);
    for _ in 0..boxes {
        let cells = read.count(2)?;
        warmth.push(
            read.take(2 * cells)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| i16::from_le_bytes(*c))
                .collect::<Vec<_>>(),
        );
    }
    let points = read.count(4)?;
    let surface: Vec<f32> = read
        .take(4 * points)?
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    let fits = warmth.len() == flow.field.boxes.len()
        && warmth
            .iter()
            .zip(&flow.field.boxes)
            .all(|(cells, b)| cells.len() == b.grid.cell_count())
        && surface.len() == flow.surface.points.len()
        && faces.iter().all(|f| (f.body as usize) < bodies.len());
    if !fits {
        return Err(damaged("its heat does not belong to its flow"));
    }
    if !read.0.is_empty() {
        return Err(damaged("it goes on after its end"));
    }
    Ok((
        key,
        CoolingResults {
            flow,
            numbers,
            ambient,
            windy,
            rayleigh,
            bodies,
            faces,
            openings,
            history,
            balance,
            change,
            warmth,
            count,
            surface,
        },
    ))
}
