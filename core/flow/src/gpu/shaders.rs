// SPDX-License-Identifier: MIT
//! The kernels (WGSL, `shaders/*.wgsl`), one module per kernel after the
//! common header. The step's 27 populations are written out one by one
//! here, by the same formulas as [`crate::collide`], so that a cell's
//! populations stay in the GPU's registers.

use std::fmt::Write as _;

use crate::lattice::{Q, opposite};

const HEADER: &str = include_str!("shaders/header.wgsl");

/// The kernels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kernel {
    Step,
    Enter,
    Explode,
    Coalesce,
    Force,
    Total,
    Gather,
    // The heat's (mitcad#6431).
    PushedStep,
    Heat,
    HeatEdges,
    HeatExplode,
    HeatSeam,
    HeatGiven,
    HeatShift,
    HeatPick,
}

impl Kernel {
    /// Every kernel, in the order of their pipelines.
    pub(super) const ALL: [Kernel; 15] = [
        Kernel::Step,
        Kernel::Enter,
        Kernel::Explode,
        Kernel::Coalesce,
        Kernel::Force,
        Kernel::Total,
        Kernel::Gather,
        Kernel::PushedStep,
        Kernel::Heat,
        Kernel::HeatEdges,
        Kernel::HeatExplode,
        Kernel::HeatSeam,
        Kernel::HeatGiven,
        Kernel::HeatShift,
        Kernel::HeatPick,
    ];

    /// The airflow's own come first: it opens no others.
    pub(super) const AIRFLOW: usize = 7;

    /// The kernel's source with the common header.
    pub(super) fn source(self) -> String {
        let body = match self {
            Kernel::Step => step(false),
            Kernel::PushedStep => step(true),
            Kernel::Enter => include_str!("shaders/enter.wgsl").to_owned(),
            Kernel::Explode => include_str!("shaders/explode.wgsl").to_owned(),
            Kernel::Coalesce => include_str!("shaders/coalesce.wgsl").to_owned(),
            Kernel::Force => include_str!("shaders/force.wgsl").to_owned(),
            Kernel::Total => include_str!("shaders/total.wgsl").to_owned(),
            Kernel::Gather => include_str!("shaders/gather.wgsl").to_owned(),
            Kernel::Heat => carrying(include_str!("shaders/heat.wgsl")),
            Kernel::HeatEdges => include_str!("shaders/heat_edges.wgsl").to_owned(),
            Kernel::HeatExplode => include_str!("shaders/heat_explode.wgsl").to_owned(),
            Kernel::HeatSeam => carrying(include_str!("shaders/heat_seam.wgsl")),
            Kernel::HeatGiven => heated(include_str!("shaders/heat_given.wgsl")),
            Kernel::HeatShift => heated(include_str!("shaders/heat_shift.wgsl")),
            Kernel::HeatPick => include_str!("shaders/heat_pick.wgsl").to_owned(),
        };
        format!("{HEADER}\n{body}")
    }

    /// Its name for the device's reports.
    pub(super) fn label(self) -> &'static str {
        match self {
            Kernel::Step => "flow_step",
            Kernel::Enter => "flow_enter",
            Kernel::Explode => "flow_explode",
            Kernel::Coalesce => "flow_coalesce",
            Kernel::Force => "flow_force",
            Kernel::Total => "flow_total",
            Kernel::Gather => "flow_gather",
            Kernel::PushedStep => "flow_pushed_step",
            Kernel::Heat => "flow_heat",
            Kernel::HeatEdges => "flow_heat_edges",
            Kernel::HeatExplode => "flow_heat_explode",
            Kernel::HeatSeam => "flow_heat_seam",
            Kernel::HeatGiven => "flow_heat_given",
            Kernel::HeatShift => "flow_heat_shift",
            Kernel::HeatPick => "flow_heat_pick",
        }
    }
}

/// A kernel that knows a box's heat.
fn heated(body: &str) -> String {
    format!("{}\n{body}", include_str!("shaders/heat_header.wgsl"))
}

/// One that lets the air carry it.
fn carrying(body: &str) -> String {
    heated(&format!(
        "{}\n{body}",
        include_str!("shaders/heat_carried.wgsl")
    ))
}

/// The buffers of a step whose air is pushed, and what keeps its velocity.
const PUSHED: &str = include_str!("shaders/pushed.wgsl");
const KEPT: &str = "air[cell] = vec4<f32>(u, v, w, air[cell].w);";

/// The step's source with its marked lines written; `pushed`: by the warm air's
/// lift, fans and vents.
fn step(pushed: bool) -> String {
    let mut out = include_str!("shaders/step.wgsl").to_owned();
    for (mark, lines) in [
        ("//@pushed", if pushed { PUSHED } else { "" }.to_owned()),
        ("//@kept", if pushed { KEPT } else { "" }.to_owned()),
        ("//@places", places()),
        ("//@read", each(|i| format!("var m{i} = f[p{i}];"))),
        // What the walls send back in place of what arrives.
        (
            "//@returned",
            around(|i| {
                let j = opposite(i);
                format!(
                    "if (bitcast<f32>(walls[wall_at + {i}u]) >= 0.0) {{ m{j} = back[back_at + {j}u]; }}"
                )
            }),
        ),
        ("//@collide", collision(pushed)),
        // The arriving populations again: their places still hold them.
        (
            "//@before",
            around(|i| {
                let j = opposite(i);
                format!(
                    "let q{i} = bitcast<f32>(walls[wall_at + {i}u]); let o{i} = select(f[p{i}], back[back_at + {i}u], bitcast<f32>(walls[wall_at + {j}u]) >= 0.0);"
                )
            }),
        ),
        (
            "//@reflect",
            around(|i| {
                let j = opposite(i);
                format!(
                    "if (q{i} >= 0.0) {{ back[back_at + {j}u] = reflected(q{i}, o{i}, m{i}, m{j}) + bitcast<f32>(walls[wall_at + WALL_ADD + {j}u]); }}"
                )
            }),
        ),
        ("//@store", each(|i| format!("f[p{}] = m{i};", opposite(i)))),
    ] {
        out = out.replacen(mark, &lines, 1);
    }
    out
}

/// A line per direction.
fn each(line: impl Fn(usize) -> String) -> String {
    (0..Q).fold(String::new(), |mut out, i| {
        let _ = writeln!(out, "{}", line(i));
        out
    })
}

/// A line per direction but the cell itself.
fn around(line: impl Fn(usize) -> String) -> String {
    (0..Q)
        .filter(|i| *i != 13)
        .fold(String::new(), |mut out, i| {
            let _ = writeln!(out, "{}", line(i));
            out
        })
}

/// Where each arriving population is read and the one leaving along the
/// opposite direction stored ([`crate::lattice::Places::arriving`]).
fn places() -> String {
    each(|i| {
        let array = format!("select({i}u, {}u, odd) * n", opposite(i));
        if i <= 13 {
            return format!("let p{i} = {array} + cell;");
        }
        let (x, y, z) = (i % 3, i / 3 % 3, i / 9);
        format!(
            "let p{i} = {array} + cell - ({x}u + {y}u * nx + {z}u * plane - (1u + nx + plane));"
        )
    })
}

/// The weights along one axis: of the directions -1, 0, 1, and of the
/// moments 0, 1, 2.
const ALONG: [f32; 3] = [1.0 / 6.0, 2.0 / 3.0, 1.0 / 6.0];
const MOMENT: [f32; 3] = [1.0, 0.0, 1.0 / 3.0];

const fn at(a: usize, b: usize, c: usize) -> usize {
    a + 3 * b + 9 * c
}

/// One axis' moments in the frame of speed `u` from its three values
/// (`collide::forward`).
fn forward(out: &mut String, [n, z, p]: [usize; 3], u: &str, k: f32) {
    let _ = writeln!(
        out,
        "{{ let s = m{p} + m{n}; let d = m{p} - m{n}; let t = s + m{z}; let a = {k:e}f + t; \
         m{n} = t; m{z} = d - {u} * a; m{p} = s - {u} * (2.0 * d - {u} * a); }}"
    );
}

/// The inverse of [`forward`].
fn backward(out: &mut String, [n, z, p]: [usize; 3], u: &str, k: f32) {
    let _ = writeln!(
        out,
        "{{ let t = m{n}; let a = {k:e}f + t; let s = {u} * {u} * a + 2.0 * ({u} * m{z}) + m{p}; \
         let d = {u} * a + m{z}; m{n} = 0.5 * (s - d); m{z} = t - s; m{p} = 0.5 * (s + d); }}"
    );
}

/// The collision of `m0` to `m26`; leaves the density less 1 in `drho` and
/// the velocity in `u`, `v`, `w`. `pushed`: as `collide::collide_pushed`.
fn collision(pushed: bool) -> String {
    let mut out = String::from("var drho = m13;\nvar j = vec3<f32>(0.0);\n");
    for i in 14..Q {
        let n = opposite(i);
        let c = [i % 3, i / 3 % 3, i / 9].map(|s| s as i32 - 1);
        let _ = writeln!(
            out,
            "drho += m{i} + m{n}; j += (m{i} - m{n}) * vec3<f32>({}.0, {}.0, {}.0);",
            c[0], c[1], c[2]
        );
    }
    out.push_str("let rho = 1.0 + drho;\nlet over = 1.0 / rho;\n");
    if pushed {
        out.push_str(
            "let speeds = halfway(cell, j * over);\n\
             let gained = rho * (speeds - j * over);\n",
        );
    } else {
        out.push_str("let speeds = j * over;\n");
    }
    out.push_str("let u = speeds.x;\nlet v = speeds.y;\nlet w = speeds.z;\n");
    let gained = if pushed {
        ["gained.x", "gained.y", "gained.z"]
    } else {
        ["0.0"; 3]
    };
    // Forwards: Z, Y, X; no moment above the third order is needed.
    for j in 0..3 {
        for i in 0..3 {
            let places = [at(i, j, 0), at(i, j, 1), at(i, j, 2)];
            forward(&mut out, places, "w", ALONG[i] * ALONG[j]);
        }
    }
    for c in 0..3 {
        for i in 0..3 {
            let places = [at(i, 0, c), at(i, 1, c), at(i, 2, c)];
            forward(&mut out, places, "v", ALONG[i] * MOMENT[c]);
        }
    }
    for c in 0..3 {
        for b in 0..3 {
            if b + c <= 3 {
                let places = [at(0, b, c), at(1, b, c), at(2, b, c)];
                forward(&mut out, places, "u", MOMENT[b] * MOMENT[c]);
            }
        }
    }
    // The cumulants, relaxed (collide.rs says what each line is).
    let m = |a, b, c| format!("m{}", at(a, b, c));
    let _ = writeln!(
        out,
        "let w1 = level.rates.x; let keep = 1.0 - w1;\n\
         let xy = keep * {}; let xz = keep * {}; let yz = keep * {};\n\
         let a0 = {}; let b0 = {}; let c0 = {};",
        m(1, 1, 0),
        m(1, 0, 1),
        m(0, 1, 1),
        m(2, 0, 0),
        m(0, 2, 0),
        m(0, 0, 2)
    );
    out.push_str(
        "let ab0 = a0 - b0; let ac0 = a0 - c0;\n\
         let du = -((0.5 * over) * (w1 * (ab0 + ac0) + (a0 + b0 + c0 - drho)));\n\
         let dv = du + (1.5 * w1) * (over * ab0);\n\
         let dw = du + (1.5 * w1) * (over * ac0);\n\
         let uu = u * u; let vv = v * v; let ww = w * w;\n\
         let shift = (3.0 * (1.0 - 0.5 * w1)) * rho;\n\
         let ab = keep * ab0 - shift * (uu * du - vv * dv);\n\
         let ac = keep * ac0 - shift * (uu * du - ww * dw);\n\
         let trace = drho - 1.5 * (rho * (uu * du + vv * dv + ww * dw));\n\
         let third = 1.0 / 3.0; let ninth = 1.0 / 9.0;\n\
         let a = third * (trace + ab + ac); let b = a - ab; let c = a - ac;\n",
    );
    for (first, second, p, q) in [
        ("xyy", "xzz", m(1, 2, 0), m(1, 0, 2)),
        ("xxy", "yzz", m(2, 1, 0), m(0, 1, 2)),
        ("xxz", "yyz", m(2, 0, 1), m(0, 2, 1)),
    ] {
        let _ = writeln!(
            out,
            "let s_{first} = relaxed({p} + {q}, level.rates.y); \
             let d_{first} = relaxed({p} - {q}, level.rates.z);\n\
             let {first} = 0.5 * (s_{first} + d_{first}); \
             let {second} = 0.5 * (s_{first} - d_{first});"
        );
    }
    let _ = writeln!(out, "let xyz = relaxed({}, level.rates.w);", m(1, 1, 1));
    out.push_str(
        "let ta = third + a; let tb = third + b; let tc = third + c;\n\
         let xy2 = xy * xy; let xz2 = xz * xz; let yz2 = yz * yz;\n\
         let xxyz = over * (ta * yz + 2.0 * (xy * xz));\n\
         let xyyz = over * (tb * xz + 2.0 * (xy * yz));\n\
         let xyzz = over * (tc * xy + 2.0 * (xz * yz));\n\
         let xxyy = over * (a * b + 2.0 * xy2 + third * (a + b) - ninth * drho);\n\
         let xxzz = over * (a * c + 2.0 * xz2 + third * (a + c) - ninth * drho);\n\
         let yyzz = over * (b * c + 2.0 * yz2 + third * (b + c) - ninth * drho);\n\
         let xyyzz = over * (tc * xyy + tb * xzz + 4.0 * (yz * xyz) + 2.0 * (xz * yyz + xy * yzz));\n\
         let xxyzz = over * (tc * xxy + ta * yzz + 4.0 * (xz * xyz) + 2.0 * (yz * xxz + xy * xzz));\n\
         let xxyyz = over * (tb * xxz + ta * yyz + 4.0 * (xy * xyz) + 2.0 * (yz * xxy + xz * xyy));\n\
         let first = 4.0 * (xyz * xyz) + (a * yyzz + b * xxzz + c * xxyy)\n\
         + ninth * (a + b + c) + third * (yyzz + xxzz + xxyy)\n\
         + 4.0 * (yz * xxyz + xz * xyyz + xy * xyzz)\n\
         + 2.0 * (xyy * xzz + xxy * yzz + xxz * yyz);\n\
         let second = 16.0 * (xy * xz * yz) + 4.0 * (xz2 * tb + yz2 * ta + xy2 * tc)\n\
         + 2.0 * (a * b * c + third * (a * b + b * c + a * c) + ninth * (a + b + c));\n\
         let rest = (1.0 / 27.0) * (drho * (1.0 - drho));\n\
         let xxyyzz = over * (first - over * (second - rest));\n",
    );
    for (place, value) in [
        (at(0, 0, 0), "drho"),
        (at(1, 0, 0), gained[0]),
        (at(0, 1, 0), gained[1]),
        (at(0, 0, 1), gained[2]),
        (at(2, 0, 0), "a"),
        (at(0, 2, 0), "b"),
        (at(0, 0, 2), "c"),
        (at(1, 1, 0), "xy"),
        (at(1, 0, 1), "xz"),
        (at(0, 1, 1), "yz"),
        (at(1, 2, 0), "xyy"),
        (at(1, 0, 2), "xzz"),
        (at(2, 1, 0), "xxy"),
        (at(0, 1, 2), "yzz"),
        (at(2, 0, 1), "xxz"),
        (at(0, 2, 1), "yyz"),
        (at(1, 1, 1), "xyz"),
        (at(2, 1, 1), "xxyz"),
        (at(1, 2, 1), "xyyz"),
        (at(1, 1, 2), "xyzz"),
        (at(2, 2, 0), "xxyy"),
        (at(2, 0, 2), "xxzz"),
        (at(0, 2, 2), "yyzz"),
        (at(1, 2, 2), "xyyzz"),
        (at(2, 1, 2), "xxyzz"),
        (at(2, 2, 1), "xxyyz"),
        (at(2, 2, 2), "xxyyzz"),
    ] {
        let _ = writeln!(out, "m{place} = {value};");
    }
    // Backwards: X, Y, Z.
    for c in 0..3 {
        for b in 0..3 {
            let places = [at(0, b, c), at(1, b, c), at(2, b, c)];
            backward(&mut out, places, "u", MOMENT[b] * MOMENT[c]);
        }
    }
    for c in 0..3 {
        for i in 0..3 {
            let places = [at(i, 0, c), at(i, 1, c), at(i, 2, c)];
            backward(&mut out, places, "v", ALONG[i] * MOMENT[c]);
        }
    }
    for j in 0..3 {
        for i in 0..3 {
            let places = [at(i, j, 0), at(i, j, 1), at(i, j, 2)];
            backward(&mut out, places, "w", ALONG[i] * ALONG[j]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kernel parses and validates as wgpu's shader compiler takes
    /// it, without a GPU, and has no mark left.
    #[test]
    fn every_kernel_compiles() {
        for kernel in Kernel::ALL {
            let source = kernel.source();
            assert!(!source.contains("//@"), "{}", kernel.label());
            let module = naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{}: {}", kernel.label(), e.emit_to_string(&source)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::default(),
            )
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}: {e:?}", kernel.label()));
            assert_eq!(module.entry_points.len(), 1, "{}", kernel.label());
        }
    }

    /// The box's uniform lies in the shaders as `super::uniform` writes its
    /// sixteen words.
    #[test]
    fn a_boxs_uniform_has_sixteen_words_in_order() {
        let module = naga::front::wgsl::parse_str(&Kernel::Step.source()).expect("the step");
        let (size, members) = module
            .types
            .iter()
            .find_map(|(_, ty)| match &ty.inner {
                naga::TypeInner::Struct { members, span }
                    if ty.name.as_deref() == Some("Level") =>
                {
                    Some((*span, members))
                }
                _ => None,
            })
            .expect("the box's uniform");
        assert_eq!(size, 64);
        let offsets: Vec<(&str, u32)> = members
            .iter()
            .map(|m| (m.name.as_deref().unwrap_or_default(), m.offset / 4))
            .collect();
        assert_eq!(
            offsets,
            [
                ("cells", 0),
                ("odd", 3),
                ("rates", 4),
                ("centre", 8),
                ("force_scale", 11),
                ("torque_scale", 12),
                ("average", 13),
                ("walls", 14),
                ("last", 15),
            ]
        );
    }

    /// The marked lines are all written: every population is read and
    /// stored. That they do the CPU's collision is what the tests on a
    /// device compare (`tests/flow/gpu.rs`).
    #[test]
    fn the_step_has_a_line_for_every_population() {
        for kernel in [Kernel::Step, Kernel::PushedStep] {
            let source = kernel.source();
            for i in 0..Q {
                assert!(source.contains(&format!("var m{i} = f[p{i}];")));
                assert!(source.contains(&format!("f[p{}] = m{i};", opposite(i))));
            }
        }
    }

    /// A device is asked for eight buffers a kernel at most, and the airflow's
    /// for six (`super::open`).
    #[test]
    fn no_kernel_has_more_buffers_than_asked_for() {
        for (number, kernel) in Kernel::ALL.into_iter().enumerate() {
            assert_eq!(kernel as usize, number);
            let buffers = kernel.source().matches("var<storage").count();
            let most = if number < Kernel::AIRFLOW { 6 } else { 8 };
            assert!(buffers <= most, "{}: {buffers}", kernel.label());
        }
    }

    /// The shaders' marks of a cell's record are the CPU's.
    #[test]
    fn a_records_marks_are_the_same_on_both() {
        use crate::heat;
        let source = Kernel::Heat.source();
        for (name, value) in [
            ("AIR", heat::AIR),
            ("OWN", heat::OWN),
            ("FLOWS", heat::FLOWS),
            ("BEHIND", heat::FAR),
            ("SEAM", heat::SEAM),
            ("AIRY", heat::AIRY),
            ("TOUCH", heat::TOUCH),
            ("HELD", heat::HELD),
            ("CELL_WORDS", heat::CELL_WORDS as u32),
        ] {
            assert!(
                source.contains(&format!("const {name} = {value}u;")),
                "{name}"
            );
        }
    }
}
