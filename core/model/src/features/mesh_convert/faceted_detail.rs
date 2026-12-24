// SPDX-License-Identifier: MIT
//! The agents' detail of an invalid faceted solid (mitcad#3476): what the
//! geometry kernel's checker finds, by face (`<feature>:import(<n>)` is
//! the `n`th face of the solids built, `BoundaryBody::solid_faces`), and
//! the measures of those faces in their planes, so that the first point where the boundary goes wrong can be
//! told from a refusal's log without another run. A person reads the
//! message in words only (`docs/ui-conventions.md`, "What a message
//! says").

use crate::boundary::{BoundaryBody, BoundarySurface};
use crate::kernel::{GeometryCheckSpec, Kernel};

/// The most findings and faces the detail describes.
const FINDINGS: usize = 6;
const FACES: usize = 8;

type Point = [f64; 3];

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn point(p: Point) -> String {
    format!("({:.4}, {:.4}, {:.4})", p[0], p[1], p[2])
}

/// The face indices `import(<n>)` in a name.
fn face_indices(name: &str, into: &mut Vec<usize>) {
    for (at, _) in name.match_indices("import(") {
        let digits: String = name[at + 7..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if let Ok(n) = digits.parse()
            && !into.contains(&n)
        {
            into.push(n);
        }
    }
}

/// The distance between two segments in a plane.
fn segment_gap(s: [[f64; 2]; 2], t: [[f64; 2]; 2]) -> f64 {
    let to = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l2 = d[0] * d[0] + d[1] * d[1];
        let k = if l2 > 0.0 {
            (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p[0] - a[0] - k * d[0]).hypot(p[1] - a[1] - k * d[1])
    };
    to(s[0], t[0], t[1])
        .min(to(s[1], t[0], t[1]))
        .min(to(t[0], s[0], s[1]))
        .min(to(t[1], s[0], s[1]))
}

/// The measures in its plane of the solids' face `f`, `order` the
/// boundary's faces in the solids' order.
fn describe(b: &BoundaryBody, order: &[usize], f: usize) -> String {
    let Some(face) = order.get(f).and_then(|&i| b.faces.get(i)) else {
        return format!("face {f}: not in the boundary");
    };
    let Some(BoundarySurface::Plane {
        origin,
        normal,
        u_dir,
    }) = b.surfaces.get(face.surface)
    else {
        return format!("face {f}: not planar");
    };
    let (origin, normal, u_dir) = (*origin, *normal, *u_dir);
    let v_dir = cross(normal, u_dir);
    let flat = |p: Point| {
        let d = sub(p, origin);
        [dot(d, u_dir), dot(d, v_dir)]
    };
    // Each loop's corners, in order.
    let loops: Vec<Vec<usize>> = face
        .loops
        .iter()
        .map(|l| {
            l.iter()
                .map(|&(e, forward)| {
                    let [s, t] = b.edges[e].vertices;
                    if forward { s } else { t }
                })
                .collect()
        })
        .collect();
    let corners: Vec<usize> = loops.iter().flatten().copied().collect();
    let mut twice = 0;
    for (i, c) in corners.iter().enumerate() {
        if corners[..i].contains(c) {
            twice += 1;
        }
    }
    let off = corners
        .iter()
        .map(|&v| dot(sub(b.vertices[v], origin), normal).abs())
        .fold(0.0_f64, f64::max);
    // Segments with their corners, and the smallest angle at a corner.
    let mut segments: Vec<([usize; 2], [[f64; 2]; 2])> = Vec::new();
    let mut sharpest = (f64::INFINITY, 0usize);
    let mut twice_area = 0.0;
    let mut perimeter = 0.0;
    let mut lengths = (f64::INFINITY, 0.0_f64);
    for l in &loops {
        let n = l.len();
        for k in 0..n {
            let (a, c) = (l[k], l[(k + 1) % n]);
            let (pa, pc) = (flat(b.vertices[a]), flat(b.vertices[c]));
            segments.push(([a, c], [pa, pc]));
            twice_area += pa[0] * pc[1] - pc[0] * pa[1];
            let length = (pc[0] - pa[0]).hypot(pc[1] - pa[1]);
            perimeter += length;
            lengths = (lengths.0.min(length), lengths.1.max(length));
            let before = flat(b.vertices[l[(k + n - 1) % n]]);
            let d1 = [before[0] - pa[0], before[1] - pa[1]];
            let d2 = [pc[0] - pa[0], pc[1] - pa[1]];
            let angle = (d1[0] * d2[1] - d1[1] * d2[0])
                .abs()
                .atan2(d1[0] * d2[0] + d1[1] * d2[1])
                .to_degrees();
            if angle < sharpest.0 {
                sharpest = (angle, a);
            }
        }
    }
    let mut closest = (f64::INFINITY, [0.0; 3]);
    let mut crossings = 0;
    for (i, (ends, s)) in segments.iter().enumerate() {
        for (other, t) in &segments[i + 1..] {
            if ends.iter().any(|v| other.contains(v)) {
                continue;
            }
            let gap = if super::faceted::segments_cross(*s, *t) {
                crossings += 1;
                0.0
            } else {
                segment_gap(*s, *t)
            };
            if gap < closest.0 {
                closest = (gap, b.vertices[ends[0]]);
            }
        }
    }
    let width = if perimeter > 0.0 {
        twice_area.abs() / perimeter
    } else {
        0.0
    };
    let sizes: Vec<String> = loops.iter().map(|l| l.len().to_string()).collect();
    format!(
        "face {f}: loops of {} corners, corners twice {twice}, sharpest corner {:.4} deg at {}, \
         closest edges not joined {:.6} mm near {}, edges crossing {crossings}, corners off its \
         plane up to {off:.6} mm, edges {:.6} to {:.4} mm, width {width:.6} mm",
        sizes.join("+"),
        sharpest.0,
        point(b.vertices[sharpest.1]),
        closest.0,
        point(closest.1),
        lengths.0,
        lengths.1,
    )
}

/// What the checker finds in the solid built of `boundary`, and the faces
/// it is about measured; empty when the kernel cannot tell.
pub(super) fn invalid_faces<K: Kernel>(
    kernel: &K,
    solid: &K::Shape,
    boundary: &BoundaryBody,
    tolerance: f64,
) -> String {
    let spec = GeometryCheckSpec {
        gap: tolerance,
        small: tolerance,
        intersections: false,
    };
    let Ok(report) = kernel.check_geometry(solid, &spec) else {
        return String::new();
    };
    let mut faces = Vec::new();
    let mut said = Vec::new();
    // The checker's own statuses first: a collapsed face is said by width.
    let mut invalid: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.severity == "invalid")
        .collect();
    invalid.sort_by_key(|f| f.detail.is_empty());
    let found = invalid.len();
    for finding in invalid.into_iter().take(FINDINGS) {
        let mut these = Vec::new();
        for name in finding.faces.iter().chain(&finding.edges) {
            face_indices(name, &mut these);
        }
        said.push(format!(
            "{} {} ({}) at {}, faces {:?}",
            finding.kind,
            finding.part,
            finding.detail,
            point(finding.at),
            these
        ));
        for n in these {
            if !faces.contains(&n) {
                faces.push(n);
            }
        }
    }
    if said.is_empty() {
        return String::new();
    }
    // (How many of how many, where not all are said.)
    let of = if found > said.len() {
        format!("{}/{found}: ", said.len())
    } else {
        String::new()
    };
    let order = boundary.solid_faces();
    let measured: Vec<String> = faces
        .iter()
        .take(FACES)
        .map(|&f| describe(boundary, &order, f))
        .collect();
    format!("check: {of}{}; {}", said.join("; "), measured.join("; "))
}
