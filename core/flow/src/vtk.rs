// SPDX-License-Identifier: MIT
//! The flow for ParaView and other viewers: every box of cells as a VTK
//! image (`.vti`, binary) and a multi-block file (`.vtm`) that names them,
//! each box hidden where a finer one has the flow. The bodies' surface with
//! its pressure is a poly data file (`.vtp`).

use std::fmt::Write as _;

use crate::cooling_results::CoolingResults;
use crate::field::{COVERED, Cell, SOLID, When};
use crate::results::Results;

/// Simulation is experimental: the comment every file has at its top, for
/// whoever opens it in another program.
pub const EXPERIMENTAL_NOTICE: &str = "MitCad Simulate is experimental: its results can be wrong. Do not size a real part, wing or machine by them alone. Check them by hand or with another program.";

/// The files of a flow, their names and contents, the `.vtm` first; the
/// others are named beside it from `stem`.
pub fn files(results: &Results, when: When, stem: &str) -> Vec<(String, Vec<u8>)> {
    files_of(results, when, stem, None)
}

/// The files of a cooling: its mean flow with the temperature (°C) of the air and
/// in the bodies, whose cells are shown too.
pub fn cooling_files(cooling: &CoolingResults, stem: &str) -> Vec<(String, Vec<u8>)> {
    files_of(&cooling.flow, When::Mean, stem, Some(cooling))
}

fn files_of(
    results: &Results,
    when: When,
    stem: &str,
    heat: Option<&CoolingResults>,
) -> Vec<(String, Vec<u8>)> {
    let mut blocks = String::new();
    let mut files = Vec::new();
    for index in 0..results.field.boxes.len() {
        let name = format!("{stem}-box-{index}.vti");
        let _ = writeln!(
            blocks,
            "<DataSet index=\"{index}\" name=\"Box {index}\" file=\"{}\"/>",
            escape(&name)
        );
        files.push((name, vti(results, when, index, heat)));
    }
    let name = format!("{stem}-surface.vtp");
    let _ = writeln!(
        blocks,
        "<DataSet index=\"{}\" name=\"Surface\" file=\"{}\"/>",
        results.field.boxes.len(),
        escape(&name)
    );
    files.push((name, vtp(results, when, heat)));
    let what = if heat.is_some() {
        "cooling; units: mm, m/s, Pa, °C"
    } else {
        "airflow; units: mm, m/s, Pa"
    };
    let text = format!(
        "<?xml version=\"1.0\"?>\n\
         <!-- {EXPERIMENTAL_NOTICE} -->\n\
         <!-- MitCad {what} -->\n\
         <VTKFile type=\"vtkMultiBlockDataSet\" version=\"1.0\" byte_order=\"LittleEndian\">\n\
         <vtkMultiBlockDataSet>\n{blocks}</vtkMultiBlockDataSet>\n</VTKFile>\n"
    );
    files.insert(0, (format!("{stem}.vtm"), text.into_bytes()));
    files
}

/// Appended raw arrays: each a byte count, then its values.
#[derive(Default)]
struct Appended(Vec<u8>);

impl Appended {
    /// Adds an array and gives its offset.
    fn add<const N: usize>(&mut self, values: impl Iterator<Item = [u8; N]>) -> usize {
        let offset = self.0.len();
        self.0.extend_from_slice(&[0; 8]);
        for value in values {
            self.0.extend_from_slice(&value);
        }
        let bytes = (self.0.len() - offset - 8) as u64;
        self.0[offset..offset + 8].copy_from_slice(&bytes.to_le_bytes());
        offset
    }

    fn close(self, mut head: String) -> Vec<u8> {
        head.push_str("<AppendedData encoding=\"raw\">\n_");
        let mut out = head.into_bytes();
        out.extend_from_slice(&self.0);
        out.extend_from_slice(b"\n</AppendedData>\n</VTKFile>\n");
        out
    }
}

const HEAD: &str = "version=\"1.0\" byte_order=\"LittleEndian\" header_type=\"UInt64\"";

/// A box's cells: `velocity` (m/s, the design's axes), `pressure` (Pa over
/// the still air's), `pressure_coefficient`, and `vtkGhostType`, which
/// hides the cells inside a body and under a finer box. With `heat` the
/// `temperature` too, and the bodies' cells are not hidden.
fn vti(results: &Results, when: When, index: usize, heat: Option<&CoolingResults>) -> Vec<u8> {
    let field = &results.field.boxes[index];
    let cells: &[Cell] = match when {
        When::Mean => &field.mean,
        When::Last => &field.last,
    };
    let grid = &field.grid;
    let flow = |cell: &Cell| crate::field::value(cell);
    let mut data = Appended::default();
    let velocity = data.add(cells.iter().flat_map(|c| {
        let v = results.frame.vector_back(flow(c).velocity);
        v.map(|v| ((v * results.speed) as f32).to_le_bytes())
    }));
    let full = results.dynamic_pressure();
    let pressure = data.add(
        cells
            .iter()
            .map(|c| ((flow(c).pressure * full) as f32).to_le_bytes()),
    );
    let coefficient = data.add(
        cells
            .iter()
            .map(|c| (flow(c).pressure as f32).to_le_bytes()),
    );
    // VTK's flags: 32 is a hidden cell, 8 one that a finer grid refines.
    let hidden = data.add(cells.iter().map(|c| {
        [match c[3] {
            SOLID if heat.is_none() => 32u8,
            COVERED => 8,
            _ => 0,
        }]
    }));
    let warm = match heat {
        Some(heat) => {
            let values = heat.cell_temperatures(index);
            let offset = data.add(values.map(|t| (t as f32).to_le_bytes()));
            array("temperature", offset)
        }
        None => String::new(),
    };
    let origin = results.frame.point_back(grid.origin);
    let [nx, ny, nz] = grid.cells;
    let extent = format!("0 {nx} 0 {ny} 0 {nz}");
    // The columns of the matrix are the tunnel's axes.
    let axes = &results.frame.axes;
    let direction: Vec<String> = (0..3)
        .flat_map(|row| axes.iter().map(move |axis| format!("{}", axis[row])))
        .collect();
    let mut head = format!("<?xml version=\"1.0\"?>\n<!-- {EXPERIMENTAL_NOTICE} -->\n");
    let _ = write!(
        head,
        "<VTKFile type=\"ImageData\" {HEAD}>\n\
         <ImageData WholeExtent=\"{extent}\" Origin=\"{} {} {}\" Spacing=\"{s} {s} {s}\" Direction=\"{}\">\n\
         <Piece Extent=\"{extent}\">\n<CellData Vectors=\"velocity\" Scalars=\"pressure\">\n",
        origin[0],
        origin[1],
        origin[2],
        direction.join(" "),
        s = grid.size
    );
    let _ = write!(
        head,
        "<DataArray type=\"Float32\" Name=\"velocity\" NumberOfComponents=\"3\" format=\"appended\" offset=\"{velocity}\"/>\n\
         <DataArray type=\"Float32\" Name=\"pressure\" format=\"appended\" offset=\"{pressure}\"/>\n\
         <DataArray type=\"Float32\" Name=\"pressure_coefficient\" format=\"appended\" offset=\"{coefficient}\"/>\n\
         {warm}<DataArray type=\"UInt8\" Name=\"vtkGhostType\" format=\"appended\" offset=\"{hidden}\"/>\n\
         </CellData>\n</Piece>\n</ImageData>\n"
    );
    data.close(head)
}

/// The bodies' surface with the pressure on it; not a number where the air
/// beside it is not resolved.
fn vtp(results: &Results, when: When, heat: Option<&CoolingResults>) -> Vec<u8> {
    let (points, flow) = results.surface_flow(when);
    let pressure: Vec<Option<f64>> = flow.iter().map(|at| at.map(|at| at.pressure)).collect();
    let triangles = &results.surface.triangles;
    let full = results.dynamic_pressure();
    let mut data = Appended::default();
    let at = data.add(points.iter().flatten().map(|v| (*v as f32).to_le_bytes()));
    let value = |scale: f64| {
        pressure
            .iter()
            .map(move |p| (p.map_or(f32::NAN, |p| (p * scale) as f32)).to_le_bytes())
    };
    let pascals = data.add(value(full));
    let coefficient = data.add(value(1.0));
    let body = data.add(results.surface.bodies.iter().map(|b| b.to_le_bytes()));
    let corners = data.add(triangles.iter().flatten().map(|i| i.to_le_bytes()));
    let ends = data.add((1..=triangles.len()).map(|k| (3 * k as u32).to_le_bytes()));
    let warm = match heat {
        Some(heat) => {
            let values = heat.surface_temperatures();
            let offset = data.add(values.iter().map(|t| (*t as f32).to_le_bytes()));
            array("temperature", offset)
        }
        None => String::new(),
    };
    let mut head = format!("<?xml version=\"1.0\"?>\n<!-- {EXPERIMENTAL_NOTICE} -->\n");
    let _ = write!(
        head,
        "<VTKFile type=\"PolyData\" {HEAD}>\n<PolyData>\n\
         <Piece NumberOfPoints=\"{}\" NumberOfVerts=\"0\" NumberOfLines=\"0\" NumberOfStrips=\"0\" NumberOfPolys=\"{}\">\n\
         <PointData Scalars=\"pressure\">\n\
         <DataArray type=\"Float32\" Name=\"pressure\" format=\"appended\" offset=\"{pascals}\"/>\n\
         <DataArray type=\"Float32\" Name=\"pressure_coefficient\" format=\"appended\" offset=\"{coefficient}\"/>\n\
         {warm}</PointData>\n<CellData Scalars=\"body\">\n\
         <DataArray type=\"UInt32\" Name=\"body\" format=\"appended\" offset=\"{body}\"/>\n</CellData>\n\
         <Points>\n<DataArray type=\"Float32\" Name=\"points\" NumberOfComponents=\"3\" format=\"appended\" offset=\"{at}\"/>\n</Points>\n\
         <Polys>\n<DataArray type=\"UInt32\" Name=\"connectivity\" format=\"appended\" offset=\"{corners}\"/>\n\
         <DataArray type=\"UInt32\" Name=\"offsets\" format=\"appended\" offset=\"{ends}\"/>\n</Polys>\n\
         </Piece>\n</PolyData>\n",
        points.len(),
        triangles.len()
    );
    data.close(head)
}

/// An array of single values.
fn array(name: &str, offset: usize) -> String {
    format!(
        "<DataArray type=\"Float32\" Name=\"{name}\" format=\"appended\" offset=\"{offset}\"/>\n"
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
