// SPDX-License-Identifier: MIT
//! STL files of triangle meshes (mitcad#17): binary, or text with
//! `ascii`, in millimetres. The model writes them from the kernel's meshes
//! ([`crate::Kernel::triangle_mesh`]), placed where the design shows the
//! bodies, as it writes 3MF files. The export writes the file as it goes
//! ([`write_to`], mitcad#5116), from each body's mesh at its placements.

use std::io::Write;

use super::TriangleMesh;

/// The bytes of an STL file of the mesh: one solid named `name`, each
/// triangle with its normal from its vertices' order (counter-clockwise
/// seen from outside).
pub fn write(mesh: &TriangleMesh, name: &str, ascii: bool) -> Vec<u8> {
    let mut data = Vec::with_capacity(if ascii {
        0
    } else {
        84 + 50 * mesh.triangles.len()
    });
    let corners = |t: &[u32; 3]| t.map(|i| mesh.vertices[i as usize]);
    // (Writing into memory does not fail.)
    let _ = write_to(
        &mut data,
        name,
        ascii,
        mesh.triangles.len(),
        mesh.triangles.iter().map(corners),
    );
    data
}

/// The longest STL file every reader can measure, in bytes: many keep a
/// file's length in 32 bits with a sign, slicers on Windows among them, and
/// say of a longer one that it holds no geometry (mitcad#7906).
pub const MOST_MEASURED: u64 = i32::MAX as u64;

/// What to say of an STL file of `bytes` that such readers cannot read;
/// None of a shorter one. The file itself is whole: others read it.
pub fn too_long_for_readers(bytes: u64) -> Option<String> {
    (bytes > MOST_MEASURED).then(|| {
        format!(
            "the STL file is {} MB: slicers on Windows and other programs that cannot read STL \
             files over {} MB may say that it has no geometry; choose a coarser refinement or \
             export fewer bodies",
            bytes.div_ceil(1_000_000),
            MOST_MEASURED / 1_000_000
        )
    })
}

/// Writes an STL file of `triangles` (each its three corners) to `out`
/// as [`write`] makes it, one triangle after another, so that neither the
/// meshes at their placements nor the file need be held whole
/// (mitcad#5116). `count` is how many there are, which a binary file
/// gives before them (at most `u32::MAX` are written, as in [`write`]).
pub fn write_to(
    out: &mut impl Write,
    name: &str,
    ascii: bool,
    count: usize,
    triangles: impl Iterator<Item = [[f64; 3]; 3]>,
) -> std::io::Result<()> {
    if ascii {
        // A name of one line, as readers take the rest of the first line.
        let name: String = name
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        writeln!(out, "solid {name}")?;
        for [a, b, c] in triangles {
            let n = normal(a, b, c);
            writeln!(out, "  facet normal {:e} {:e} {:e}", n[0], n[1], n[2])?;
            out.write_all(b"    outer loop\n")?;
            for p in [a, b, c] {
                writeln!(out, "      vertex {:e} {:e} {:e}", p[0], p[1], p[2])?;
            }
            out.write_all(b"    endloop\n  endfacet\n")?;
        }
        writeln!(out, "endsolid {name}")?;
        return Ok(());
    }
    // An 80-byte header that does not start with "solid" (text STL), the
    // count, then 50 bytes per triangle.
    let mut header = format!("{} binary STL", mitcad_appinfo::program()).into_bytes();
    header.resize(80, b' ');
    out.write_all(&header)?;
    let count = u32::try_from(count).unwrap_or(u32::MAX);
    out.write_all(&count.to_le_bytes())?;
    // The normal and the corners as 32-bit floats, then an attribute of 0.
    let mut record = [0u8; 50];
    for [a, b, c] in triangles.take(count as usize) {
        for (k, v) in [normal(a, b, c), a, b, c].iter().enumerate() {
            for (j, x) in v.iter().enumerate() {
                let at = 12 * k + 4 * j;
                record[at..at + 4].copy_from_slice(&(*x as f32).to_le_bytes());
            }
        }
        out.write_all(&record)?;
    }
    Ok(())
}

/// The unit normal of a triangle; zero when it has no area.
fn normal(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length > 0.0 {
        n.map(|x| x / length)
    } else {
        [0.0; 3]
    }
}

/// The triangles of an STL file (binary or text), for tests.
#[cfg(any(test, feature = "testing"))]
pub fn read(data: &[u8]) -> Vec<[[f64; 3]; 3]> {
    if data.starts_with(b"solid ") {
        let text = std::str::from_utf8(data).unwrap();
        let points: Vec<[f64; 3]> = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix("vertex "))
            .map(|p| {
                let v: Vec<f64> = p.split_whitespace().map(|x| x.parse().unwrap()).collect();
                [v[0], v[1], v[2]]
            })
            .collect();
        return points.chunks(3).map(|t| [t[0], t[1], t[2]]).collect();
    }
    let count = u32::from_le_bytes(data[80..84].try_into().unwrap()) as usize;
    assert_eq!(data.len(), 84 + 50 * count, "the size of a binary STL file");
    let float = |at: usize| f64::from(f32::from_le_bytes(data[at..at + 4].try_into().unwrap()));
    (0..count)
        .map(|i| {
            let at = 84 + 50 * i + 12; // after the normal
            std::array::from_fn(|v| std::array::from_fn(|x| float(at + 12 * v + 4 * x)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tetrahedron() -> TriangleMesh {
        TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [0.0, 10.0, 0.0],
                [0.0, 0.0, 10.0],
            ],
            triangles: vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]],
        }
    }

    /// A file longer than 32 bits with a sign can say is told of, with its
    /// size (mitcad#7906: the reported one, 43,176,506 triangles); one just
    /// as long as they can is not.
    #[test]
    fn a_file_longer_than_readers_can_measure_is_told_of() {
        let bytes = |triangles: u64| 84 + 50 * triangles;
        let told = too_long_for_readers(bytes(43_176_506)).unwrap();
        assert!(told.contains("2159 MB"), "{told}");
        assert!(told.contains("over 2147 MB"), "{told}");
        assert_eq!(too_long_for_readers((1 << 31) - 1), None);
        assert!(too_long_for_readers(1 << 31).is_some());
    }

    /// The file written as it goes (mitcad#5116) is, byte for byte, the
    /// file of one mesh holding every copy, in both kinds of STL.
    #[test]
    fn a_file_written_as_it_goes_is_that_of_the_whole_mesh() {
        let mesh = tetrahedron();
        let moves = [[0.0, 0.0, 0.0], [25.0, 0.0, 0.0], [0.0, -12.5, 3.25]];
        let mut whole = TriangleMesh::default();
        for shift in moves {
            let first = whole.vertices.len() as u32;
            whole.vertices.extend(
                mesh.vertices
                    .iter()
                    .map(|v| [v[0] + shift[0], v[1] + shift[1], v[2] + shift[2]]),
            );
            whole
                .triangles
                .extend(mesh.triangles.iter().map(|t| t.map(|i| first + i)));
        }
        let mesh = &mesh;
        for ascii in [false, true] {
            let mut streamed = Vec::new();
            let triangles = moves.iter().flat_map(|shift| {
                mesh.triangles.iter().map(move |t| {
                    t.map(|i| {
                        let v = mesh.vertices[i as usize];
                        [v[0] + shift[0], v[1] + shift[1], v[2] + shift[2]]
                    })
                })
            });
            write_to(&mut streamed, "copies", ascii, 12, triangles).unwrap();
            assert_eq!(streamed, write(&whole, "copies", ascii), "ascii {ascii}");
            let back = read(&streamed);
            assert_eq!(back.len(), 12);
            // The second copy's second triangle: its last corner moved.
            assert_eq!(back[5][2], [25.0, 0.0, 10.0]);
        }
    }

    /// A writer that fails part way: its error, not a file cut short in
    /// silence.
    #[test]
    fn a_failed_write_is_an_error() {
        struct Full(usize);
        impl Write for Full {
            fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
                if self.0 < data.len() {
                    return Err(std::io::Error::other("the disk is full"));
                }
                self.0 -= data.len();
                Ok(data.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mesh = tetrahedron();
        let corners = |t: &[u32; 3]| t.map(|i| mesh.vertices[i as usize]);
        for ascii in [false, true] {
            let error = write_to(
                &mut Full(150),
                "full",
                ascii,
                4,
                mesh.triangles.iter().map(corners),
            )
            .unwrap_err();
            assert_eq!(error.to_string(), "the disk is full");
        }
    }
}
