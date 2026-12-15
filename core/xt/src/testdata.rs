// SPDX-License-Identifier: MIT
//! Small XT bodies made with the writer, for tests here and in the
//! `.sldprt` reader: a cube (planes and lines, one face coloured) and a
//! cylinder (its two circular edges ring edges without vertices), as a
//! part (the body the root) or a partition (a world holding the body).

use crate::read::Value;
use crate::schema::node;
use crate::write::{Writer, base_node};

fn c(ch: u8) -> Value {
    Value::Int(i64::from(ch))
}

fn p(i: u32) -> Value {
    Value::Ptr(i)
}

fn v(x: [f64; 3]) -> Value {
    Value::Vector(x)
}

/// Node indices handed out in order.
struct Ids(u32);

impl Ids {
    fn next(&mut self) -> u32 {
        self.0 += 1;
        self.0
    }
}

/// The nodes common to every test body: the body, its exterior void
/// region and solid region, a shell of each, written by `faces`.
struct Frame {
    world: Option<u32>,
    body: u32,
    void_region: u32,
    solid_region: u32,
    void_shell: u32,
    solid_shell: u32,
}

fn frame(ids: &mut Ids, partition: bool) -> Frame {
    let world = partition.then(|| ids.next());
    Frame {
        world,
        body: ids.next(),
        void_region: ids.next(),
        solid_region: ids.next(),
        void_shell: ids.next(),
        solid_shell: ids.next(),
    }
}

fn write_frame(w: &mut Writer, f: &Frame, first_face: u32) {
    if let Some(world) = f.world {
        w.node(base_node(
            node::WORLD,
            world,
            &[("body", p(f.body)), ("alive", Value::Int(1))],
        ));
    }
    w.node(base_node(
        node::BODY,
        f.body,
        &[
            ("body_type", Value::Int(1)),
            ("region", p(f.void_region)),
            ("owner", p(f.world.unwrap_or(0))),
        ],
    ));
    w.node(base_node(
        node::REGION,
        f.void_region,
        &[
            ("body", p(f.body)),
            ("next", p(f.solid_region)),
            ("shell", p(f.void_shell)),
            ("type", c(b'V')),
        ],
    ));
    w.node(base_node(
        node::REGION,
        f.solid_region,
        &[
            ("body", p(f.body)),
            ("previous", p(f.void_region)),
            ("shell", p(f.solid_shell)),
            ("type", c(b'S')),
        ],
    ));
    w.node(base_node(
        node::SHELL,
        f.void_shell,
        &[("region", p(f.void_region)), ("front_face", p(first_face))],
    ));
    w.node(base_node(
        node::SHELL,
        f.solid_shell,
        &[
            ("body", p(f.body)),
            ("region", p(f.solid_region)),
            ("face", p(first_face)),
        ],
    ));
}

/// A cube of `size` metres from the origin; its +z face red (`SDL/TYSA_COLOUR`).
pub fn cube(size: f64, partition: bool) -> Vec<u8> {
    let w = if partition {
        Writer::partition(true)
    } else {
        Writer::part(true)
    };
    cube_written(size, partition, w)
}

/// The cube as modeller version 13 wrote it: no embedded schema, a BODY
/// of fewer fields (mitcad#2929).
pub fn version_13_cube(size: f64) -> Vec<u8> {
    cube_written(size, false, Writer::version_13_part())
}

/// The cube as a version between 14 and 23 writes it (17 here): its schema
/// embedded, every node type, the BODY too, equal to the base's
/// (mitcad#4887).
pub fn version_17_cube(size: f64, partition: bool) -> Vec<u8> {
    cube_written(size, partition, Writer::version_17(partition))
}

fn cube_written(size: f64, partition: bool, mut w: Writer) -> Vec<u8> {
    let mut ids = Ids(0);
    let f = frame(&mut ids, partition);
    let corner = |i: usize| {
        [
            (i & 1) as f64 * size,
            ((i >> 1) & 1) as f64 * size,
            ((i >> 2) & 1) as f64 * size,
        ]
    };
    // Each face's corners anticlockwise seen from outside, its normal.
    let faces: [([usize; 4], [f64; 3]); 6] = [
        ([0, 4, 6, 2], [-1.0, 0.0, 0.0]),
        ([1, 3, 7, 5], [1.0, 0.0, 0.0]),
        ([0, 1, 5, 4], [0.0, -1.0, 0.0]),
        ([2, 6, 7, 3], [0.0, 1.0, 0.0]),
        ([0, 2, 3, 1], [0.0, 0.0, -1.0]),
        ([4, 5, 7, 6], [0.0, 0.0, 1.0]),
    ];
    let face_ids: Vec<u32> = (0..6).map(|_| ids.next()).collect();
    let loop_ids: Vec<u32> = (0..6).map(|_| ids.next()).collect();
    let plane_ids: Vec<u32> = (0..6).map(|_| ids.next()).collect();
    let vertex_ids: Vec<u32> = (0..8).map(|_| ids.next()).collect();
    let point_ids: Vec<u32> = (0..8).map(|_| ids.next()).collect();
    // Edges by their corners (low, high), each with a line and two fins.
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for (corners, _) in &faces {
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            let e = (a.min(b), a.max(b));
            if !edges.contains(&e) {
                edges.push(e);
            }
        }
    }
    let edge_ids: Vec<u32> = edges.iter().map(|_| ids.next()).collect();
    let line_ids: Vec<u32> = edges.iter().map(|_| ids.next()).collect();
    // The fin of each face's side: (face, k) -> id.
    let fin_ids: Vec<Vec<u32>> = (0..6)
        .map(|_| (0..4).map(|_| ids.next()).collect())
        .collect();
    let colour = [ids.next(), ids.next(), ids.next(), ids.next()];
    let face_id = [ids.next(), ids.next(), ids.next(), ids.next()];
    let later_id = [ids.next(), ids.next()];

    write_frame(&mut w, &f, face_ids[0]);
    for (i, (corners, normal)) in faces.iter().enumerate() {
        let x_axis = if normal[2].abs() > 0.5 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        let mut fields = vec![
            ("loop", p(loop_ids[i])),
            ("shell", p(f.solid_shell)),
            ("front_shell", p(f.void_shell)),
            ("surface", p(plane_ids[i])),
            ("sense", c(b'+')),
            ("next", p(face_ids.get(i + 1).copied().unwrap_or(0))),
            ("next_front", p(face_ids.get(i + 1).copied().unwrap_or(0))),
            ("node_id", Value::Int(i64::from(face_ids[i]))),
        ];
        if i == 5 {
            fields.push(("attributes_groups", p(colour[0])));
        }
        w.node(base_node(node::FACE, face_ids[i], &fields));
        w.node(base_node(
            node::LOOP,
            loop_ids[i],
            &[("fin", p(fin_ids[i][0])), ("face", p(face_ids[i]))],
        ));
        w.node(base_node(
            node::PLANE,
            plane_ids[i],
            &[
                ("owner", p(face_ids[i])),
                ("sense", c(b'+')),
                ("pvec", v(corner(corners[0]))),
                ("normal", v(*normal)),
                ("x_axis", v(x_axis)),
            ],
        ));
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            let e = edges
                .iter()
                .position(|&x| x == (a.min(b), a.max(b)))
                .expect("an edge");
            // The fin of the other face on this edge.
            let other = faces
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .find_map(|(j, (cs, _))| {
                    (0..4)
                        .find(|&m| (cs[m], cs[(m + 1) % 4]) == (b, a))
                        .map(|m| fin_ids[j][m])
                })
                .expect("the other fin");
            w.node(base_node(
                node::FIN,
                fin_ids[i][k],
                &[
                    ("loop", p(loop_ids[i])),
                    ("forward", p(fin_ids[i][(k + 1) % 4])),
                    ("backward", p(fin_ids[i][(k + 3) % 4])),
                    ("vertex", p(vertex_ids[b])),
                    ("other", p(other)),
                    ("edge", p(edge_ids[e])),
                    ("sense", c(if a < b { b'+' } else { b'-' })),
                ],
            ));
        }
    }
    for (e, &(a, b)) in edges.iter().enumerate() {
        // Its positive fin: the side running from a to b.
        let positive = faces
            .iter()
            .enumerate()
            .find_map(|(j, (cs, _))| {
                (0..4)
                    .find(|&m| (cs[m], cs[(m + 1) % 4]) == (a, b))
                    .map(|m| fin_ids[j][m])
            })
            .expect("a positive fin");
        w.node(base_node(
            node::EDGE,
            edge_ids[e],
            &[
                ("fin", p(positive)),
                ("curve", p(line_ids[e])),
                ("owner", p(f.body)),
                ("node_id", Value::Int(i64::from(edge_ids[e]))),
            ],
        ));
        let (pa, pb) = (corner(a), corner(b));
        let d = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        w.node(base_node(
            node::LINE,
            line_ids[e],
            &[
                ("owner", p(edge_ids[e])),
                ("sense", c(b'+')),
                ("pvec", v(pa)),
                ("direction", v([d[0] / len, d[1] / len, d[2] / len])),
            ],
        ));
    }
    for i in 0..8 {
        w.node(base_node(
            node::VERTEX,
            vertex_ids[i],
            &[("point", p(point_ids[i])), ("owner", p(f.body))],
        ));
        w.node(base_node(
            node::POINT,
            point_ids[i],
            &[("owner", p(vertex_ids[i])), ("pvec", v(corner(i)))],
        ));
    }
    // The +z face's colour: an attribute of the colour's definition with
    // its three values.
    let [attribute, definition, name, values] = colour;
    w.node(base_node(
        node::ATTRIBUTE,
        attribute,
        &[
            ("definition", p(definition)),
            ("owner", p(face_ids[5])),
            ("next", p(later_id[0])),
            ("fields", Value::Ptrs(vec![values])),
        ],
    ));
    // Its ids: attributes whose first field is empty and whose second
    // holds the integers (as the files write it), a later feature's name
    // first, then the earlier one.
    let [id_attribute, id_definition, id_name, id_values] = face_id;
    let [later_attribute, later_values] = later_id;
    w.node(base_node(
        node::ATTRIBUTE,
        later_attribute,
        &[
            ("definition", p(id_definition)),
            ("owner", p(face_ids[5])),
            ("next", p(id_attribute)),
            ("fields", Value::Ptrs(vec![0, later_values])),
        ],
    ));
    w.node(base_node(
        node::INT_VALUES,
        later_values,
        &[(
            "values",
            Value::Ints(vec![81, 214, 1_363_824_034, 0, 0, 0, 0]),
        )],
    ));
    w.node(base_node(
        node::ATTRIBUTE,
        id_attribute,
        &[
            ("definition", p(id_definition)),
            ("owner", p(face_ids[5])),
            ("fields", Value::Ptrs(vec![0, id_values])),
        ],
    ));
    w.node(base_node(
        node::ATTRIB_DEF,
        id_definition,
        &[
            ("identifier", p(id_name)),
            ("type_id", Value::Int(9000)),
            ("fields", Value::Ints(vec![9, 1])),
        ],
    ));
    w.node(base_node(
        node::ATT_DEF_ID,
        id_name,
        &[("string", Value::Text("FACE_ID_2001".into()))],
    ));
    w.node(base_node(
        node::INT_VALUES,
        id_values,
        &[("values", Value::Ints(vec![74, 30, 1_718_509_253, 0, 4]))],
    ));
    w.node(base_node(
        node::ATTRIB_DEF,
        definition,
        &[
            ("identifier", p(name)),
            ("type_id", Value::Int(8001)),
            ("fields", Value::Ints(vec![2])),
        ],
    ));
    w.node(base_node(
        node::ATT_DEF_ID,
        name,
        &[("string", Value::Text("SDL/TYSA_COLOUR".into()))],
    ));
    w.node(base_node(
        node::REAL_VALUES,
        values,
        &[("values", Value::Reals(vec![1.0, 0.0, 0.0]))],
    ));
    w.finish()
}

/// A cylinder of `radius` and `height` metres on the xy plane about z:
/// its circular edges are ring edges.
pub fn cylinder(radius: f64, height: f64, partition: bool) -> Vec<u8> {
    let mut ids = Ids(0);
    let f = frame(&mut ids, partition);
    let [bottom, top, side] = [ids.next(), ids.next(), ids.next()];
    let [bottom_loop, top_loop, side_bottom_loop, side_top_loop] =
        [ids.next(), ids.next(), ids.next(), ids.next()];
    let [bottom_plane, top_plane, wall] = [ids.next(), ids.next(), ids.next()];
    let [bottom_edge, top_edge] = [ids.next(), ids.next()];
    let [bottom_circle, top_circle] = [ids.next(), ids.next()];
    let [fin_bottom, fin_side_bottom, fin_top, fin_side_top] =
        [ids.next(), ids.next(), ids.next(), ids.next()];
    let mut w = if partition {
        Writer::partition(true)
    } else {
        Writer::part(true)
    };
    write_frame(&mut w, &f, bottom);
    let face = |id: u32, l: u32, s: u32, next: u32| {
        base_node(
            node::FACE,
            id,
            &[
                ("loop", p(l)),
                ("shell", p(f.solid_shell)),
                ("front_shell", p(f.void_shell)),
                ("surface", p(s)),
                ("sense", c(b'+')),
                ("next", p(next)),
                ("next_front", p(next)),
            ],
        )
    };
    w.node(face(bottom, bottom_loop, bottom_plane, top));
    w.node(face(top, top_loop, top_plane, side));
    w.node(face(side, side_bottom_loop, wall, 0));
    let lp = |id: u32, fin: u32, face: u32, next: u32| {
        base_node(
            node::LOOP,
            id,
            &[("fin", p(fin)), ("face", p(face)), ("next", p(next))],
        )
    };
    w.node(lp(bottom_loop, fin_bottom, bottom, 0));
    w.node(lp(top_loop, fin_top, top, 0));
    w.node(lp(side_bottom_loop, fin_side_bottom, side, side_top_loop));
    w.node(lp(side_top_loop, fin_side_top, side, 0));
    let plane = |id: u32, owner: u32, z: f64, nz: f64| {
        base_node(
            node::PLANE,
            id,
            &[
                ("owner", p(owner)),
                ("sense", c(b'+')),
                ("pvec", v([0.0, 0.0, z])),
                ("normal", v([0.0, 0.0, nz])),
                ("x_axis", v([1.0, 0.0, 0.0])),
            ],
        )
    };
    w.node(plane(bottom_plane, bottom, 0.0, -1.0));
    w.node(plane(top_plane, top, height, 1.0));
    w.node(base_node(
        node::CYLINDER,
        wall,
        &[
            ("owner", p(side)),
            ("sense", c(b'+')),
            ("pvec", v([0.0; 3])),
            ("axis", v([0.0, 0.0, 1.0])),
            ("radius", Value::Real(radius)),
            ("x_axis", v([1.0, 0.0, 0.0])),
        ],
    ));
    // Both circles run anticlockwise about z: the top face's fin and the
    // wall's bottom fin run with them.
    let edge = |id: u32, fin: u32, curve: u32| {
        base_node(
            node::EDGE,
            id,
            &[("fin", p(fin)), ("curve", p(curve)), ("owner", p(f.body))],
        )
    };
    w.node(edge(bottom_edge, fin_side_bottom, bottom_circle));
    w.node(edge(top_edge, fin_top, top_circle));
    let circle = |id: u32, owner: u32, z: f64| {
        base_node(
            node::CIRCLE,
            id,
            &[
                ("owner", p(owner)),
                ("sense", c(b'+')),
                ("centre", v([0.0, 0.0, z])),
                ("normal", v([0.0, 0.0, 1.0])),
                ("x_axis", v([1.0, 0.0, 0.0])),
                ("radius", Value::Real(radius)),
            ],
        )
    };
    w.node(circle(bottom_circle, bottom_edge, 0.0));
    w.node(circle(top_circle, top_edge, height));
    let fin = |id: u32, l: u32, other: u32, e: u32, sense: u8| {
        base_node(
            node::FIN,
            id,
            &[
                ("loop", p(l)),
                ("forward", p(id)),
                ("backward", p(id)),
                ("other", p(other)),
                ("edge", p(e)),
                ("sense", c(sense)),
            ],
        )
    };
    w.node(fin(
        fin_bottom,
        bottom_loop,
        fin_side_bottom,
        bottom_edge,
        b'-',
    ));
    w.node(fin(
        fin_side_bottom,
        side_bottom_loop,
        fin_bottom,
        bottom_edge,
        b'+',
    ));
    w.node(fin(fin_top, top_loop, fin_side_top, top_edge, b'+'));
    w.node(fin(fin_side_top, side_top_loop, fin_top, top_edge, b'-'));
    w.finish()
}
