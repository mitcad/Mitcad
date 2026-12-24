// SPDX-License-Identifier: MIT
//! The mesh and one load case's results as a VTK unstructured grid file
//! (`.vtu`, XML, ASCII), for ParaView and for comparing with other
//! solvers' outputs (mitcad#1335, section 14: VTK export). Quadratic
//! tetrahedra are VTK's cell type 24, whose node order is the tet10's
//! ([`crate::mesh::TET10_EDGES`]: corners, then the edges 01, 12, 20, 03,
//! 13, 23).
//!
//! Point data: `displacement` (a vector), `von_mises`, `stress` and
//! `strain` (symmetric tensors, the components xx, yy, zz, xy, yz, xz, as
//! VTK orders them), averaged at the nodes. Cell data: `body`. The units
//! are stated in a comment at the top.

use std::fmt::Write as _;

use crate::analysis::StaticResult;
use crate::mesh::Mesh;
use crate::tensor::SymTensor;

/// VTK's quadratic tetrahedron.
const VTK_QUADRATIC_TETRA: u8 = 24;

/// Simulation is experimental: the comment every file has at its top, for
/// whoever opens it in another program.
pub const EXPERIMENTAL_NOTICE: &str = "MitCad Simulate is experimental: its results can be wrong. Do not size a real part, wing or machine by them alone. Check them by hand or with another program.";

/// The `.vtu` text of `mesh` with the results of `result`. `units` names
/// the units (`"mm, N, MPa"`).
pub fn vtu(mesh: &Mesh, result: &StaticResult, units: &str) -> String {
    let mut out = String::new();
    let points = mesh.nodes.len();
    let cells = mesh.elements.len();
    let stress = result.nodal_stress(mesh);
    let strain = result.nodal_strain(mesh);
    let _ = writeln!(out, "<?xml version=\"1.0\"?>");
    let _ = writeln!(out, "<!-- {EXPERIMENTAL_NOTICE} -->");
    let _ = writeln!(
        out,
        "<!-- MitCad static analysis, load case {}; units: {} -->",
        escape(&result.load_case),
        escape(units)
    );
    out.push_str(
        "<VTKFile type=\"UnstructuredGrid\" version=\"0.1\" byte_order=\"LittleEndian\">\n",
    );
    out.push_str("<UnstructuredGrid>\n");
    let _ = writeln!(
        out,
        "<Piece NumberOfPoints=\"{points}\" NumberOfCells=\"{cells}\">"
    );
    out.push_str("<PointData Vectors=\"displacement\" Scalars=\"von_mises\">\n");
    array(
        &mut out,
        "Float64",
        "displacement",
        3,
        result.displacement.iter().flatten(),
    );
    let von_mises: Vec<f64> = stress.iter().map(SymTensor::von_mises).collect();
    array(&mut out, "Float64", "von_mises", 1, von_mises.iter());
    array(
        &mut out,
        "Float64",
        "stress",
        6,
        stress.iter().flat_map(|t| t.0.iter()),
    );
    array(
        &mut out,
        "Float64",
        "strain",
        6,
        strain.iter().flat_map(|t| t.0.iter()),
    );
    out.push_str("</PointData>\n");
    out.push_str("<CellData Scalars=\"body\">\n");
    let bodies: Vec<f64> = mesh
        .elements
        .iter()
        .map(|element| element.body as f64)
        .collect();
    array(&mut out, "Int32", "body", 1, bodies.iter());
    out.push_str("</CellData>\n");
    out.push_str("<Points>\n");
    array(
        &mut out,
        "Float64",
        "points",
        3,
        mesh.nodes.iter().flatten(),
    );
    out.push_str("</Points>\n");
    out.push_str("<Cells>\n");
    let connectivity: Vec<f64> = mesh
        .elements
        .iter()
        .flat_map(|element| element.nodes.map(|node| node as f64))
        .collect();
    array(&mut out, "Int64", "connectivity", 1, connectivity.iter());
    let offsets: Vec<f64> = (1..=cells).map(|cell| (10 * cell) as f64).collect();
    array(&mut out, "Int64", "offsets", 1, offsets.iter());
    let types = vec![f64::from(VTK_QUADRATIC_TETRA); cells];
    array(&mut out, "UInt8", "types", 1, types.iter());
    out.push_str("</Cells>\n</Piece>\n</UnstructuredGrid>\n</VTKFile>\n");
    out
}

fn array<'a>(
    out: &mut String,
    kind: &str,
    name: &str,
    components: usize,
    values: impl Iterator<Item = &'a f64>,
) {
    let _ = write!(out, "<DataArray type=\"{kind}\" Name=\"{name}\"");
    if components > 1 {
        let _ = write!(out, " NumberOfComponents=\"{components}\"");
    }
    out.push_str(" format=\"ascii\">\n");
    let integer = kind != "Float64";
    for (index, value) in values.enumerate() {
        if index > 0 {
            out.push(if index % (components.max(1) * 4) == 0 {
                '\n'
            } else {
                ' '
            });
        }
        if integer {
            let _ = write!(out, "{}", *value as i64);
        } else {
            let _ = write!(out, "{value:e}");
        }
    }
    out.push_str("\n</DataArray>\n");
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace("--", "- -")
}

/// The `.vtu` text of `mesh` with a heat conduction's results
/// (mitcad#3277): point data `temperature` and `heat_flux` (a vector,
/// averaged at the nodes), cell data `body`. `units` names the units
/// (`"mm, °C, W/m²"`).
pub fn thermal_vtu(mesh: &Mesh, solution: &crate::thermal::ThermalSolution, units: &str) -> String {
    thermal_vtu_at(mesh, solution, units, None)
}

/// [`thermal_vtu`] of a study over time at `time`, in seconds, `solution`
/// being the one at that time (mitcad#6152); `None` for a steady one.
pub fn thermal_vtu_at(
    mesh: &Mesh,
    solution: &crate::thermal::ThermalSolution,
    units: &str,
    time: Option<f64>,
) -> String {
    let mut out = String::new();
    let points = mesh.nodes.len();
    let cells = mesh.elements.len();
    let flux = solution.nodal_flux(mesh);
    let _ = writeln!(out, "<?xml version=\"1.0\"?>");
    let _ = writeln!(out, "<!-- {EXPERIMENTAL_NOTICE} -->");
    let _ = match time {
        None => writeln!(
            out,
            "<!-- MitCad steady-state thermal analysis; units: {} -->",
            escape(units)
        ),
        Some(time) => writeln!(
            out,
            "<!-- MitCad thermal analysis over time, at {time} s; units: {} -->",
            escape(units)
        ),
    };
    out.push_str(
        "<VTKFile type=\"UnstructuredGrid\" version=\"0.1\" byte_order=\"LittleEndian\">\n",
    );
    out.push_str("<UnstructuredGrid>\n");
    let _ = writeln!(
        out,
        "<Piece NumberOfPoints=\"{points}\" NumberOfCells=\"{cells}\">"
    );
    out.push_str("<PointData Vectors=\"heat_flux\" Scalars=\"temperature\">\n");
    array(
        &mut out,
        "Float64",
        "temperature",
        1,
        solution.temperature.iter(),
    );
    array(&mut out, "Float64", "heat_flux", 3, flux.iter().flatten());
    out.push_str("</PointData>\n");
    out.push_str("<CellData Scalars=\"body\">\n");
    let bodies: Vec<f64> = mesh
        .elements
        .iter()
        .map(|element| element.body as f64)
        .collect();
    array(&mut out, "Int32", "body", 1, bodies.iter());
    out.push_str("</CellData>\n");
    out.push_str("<Points>\n");
    array(
        &mut out,
        "Float64",
        "points",
        3,
        mesh.nodes.iter().flatten(),
    );
    out.push_str("</Points>\n");
    out.push_str("<Cells>\n");
    let connectivity: Vec<f64> = mesh
        .elements
        .iter()
        .flat_map(|element| element.nodes.map(|node| node as f64))
        .collect();
    array(&mut out, "Int64", "connectivity", 1, connectivity.iter());
    let offsets: Vec<f64> = (1..=cells).map(|cell| (10 * cell) as f64).collect();
    array(&mut out, "Int64", "offsets", 1, offsets.iter());
    let types = vec![f64::from(VTK_QUADRATIC_TETRA); cells];
    array(&mut out, "UInt8", "types", 1, types.iter());
    out.push_str("</Cells>\n</Piece>\n</UnstructuredGrid>\n</VTKFile>\n");
    out
}
