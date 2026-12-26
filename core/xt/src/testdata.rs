// SPDX-License-Identifier: MIT
//! Small XT bodies made with the writer, for tests here and in the
//! `.sldprt` reader: a cube (planes and lines, one face coloured) and a
//! cylinder (its two circular edges ring edges without vertices), as a
//! part (the body the root) or a partition (a world holding the body);
//! and as XT files (mitcad#5979) in the text form or neutral binary, a
//! cube with a face on foreign geometry, and an assembly of two instances
//! of one named cube.

use crate::convert::Attribute;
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

fn write_frame(w: &mut Writer, f: &Frame, first_face: u32, attributes: u32) {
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
            ("attributes_groups", p(attributes)),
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
    cube_nodes(&mut w, &mut Ids(0), size, partition, Extras::default());
    w.finish()
}

/// What a test body carries besides its geometry (mitcad#5979).
#[derive(Clone, Copy, Default)]
struct Extras<'a> {
    /// The body's name (`SDL/TYSA_NAME`).
    name: Option<&'a str>,
    /// The first face's surface foreign geometry, which the converter does
    /// not read.
    foreign_face: bool,
    /// The body's attributes, and those of its second face (+x)
    /// (mitcad#6766).
    body_attributes: &'a [Attribute],
    face_attributes: &'a [Attribute],
}

/// The nodes of a list of attributes (mitcad#6766): each one's attribute,
/// definition, name and values, chained in their order.
struct AttributeIds(Vec<[u32; 6]>);

impl AttributeIds {
    fn new(ids: &mut Ids, attributes: &[Attribute]) -> AttributeIds {
        AttributeIds(
            attributes
                .iter()
                .map(|_| std::array::from_fn(|_| ids.next()))
                .collect(),
        )
    }

    /// The first attribute's node, `after` when there is none.
    fn first(&self, after: u32) -> u32 {
        self.0.first().map_or(after, |a| a[0])
    }

    /// Writes the attributes of `owner`, `after` the node after the last.
    fn write(&self, w: &mut Writer, owner: u32, attributes: &[Attribute], after: u32) {
        for (i, (a, ids)) in attributes.iter().zip(&self.0).enumerate() {
            let [attribute, definition, identifier, ints, reals, text] = *ids;
            let next = self.0.get(i + 1).map_or(after, |n| n[0]);
            let held = |held: bool, id: u32| if held { id } else { 0 };
            w.node(base_node(
                node::ATTRIBUTE,
                attribute,
                &[
                    ("definition", p(definition)),
                    ("owner", p(owner)),
                    ("next", p(next)),
                    (
                        "fields",
                        Value::Ptrs(vec![
                            held(!a.ints.is_empty(), ints),
                            held(!a.reals.is_empty(), reals),
                            held(!a.text.is_empty(), text),
                        ]),
                    ),
                ],
            ));
            w.node(base_node(
                node::ATTRIB_DEF,
                definition,
                &[
                    ("identifier", p(identifier)),
                    ("type_id", Value::Int(9100)),
                    ("fields", Value::Ints(vec![1, 2, 3])),
                ],
            ));
            w.node(base_node(
                node::ATT_DEF_ID,
                identifier,
                &[("string", Value::Text(a.name.clone()))],
            ));
            if !a.ints.is_empty() {
                w.node(base_node(
                    node::INT_VALUES,
                    ints,
                    &[("values", Value::Ints(a.ints.clone()))],
                ));
            }
            if !a.reals.is_empty() {
                w.node(base_node(
                    node::REAL_VALUES,
                    reals,
                    &[("values", Value::Reals(a.reals.clone()))],
                ));
            }
            if !a.text.is_empty() {
                w.node(base_node(
                    node::CHAR_VALUES,
                    text,
                    &[("values", Value::Text(a.text.clone()))],
                ));
            }
        }
    }
}

/// The cube's nodes, their indices from `ids` on; the body's index.
fn cube_nodes(w: &mut Writer, ids: &mut Ids, size: f64, partition: bool, extras: Extras) -> u32 {
    let f = frame(ids, partition);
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
    let name_ids = extras.name.map(|_| NameIds::new(ids));
    let body_attributes = AttributeIds::new(ids, extras.body_attributes);
    let face_attributes = AttributeIds::new(ids, extras.face_attributes);

    let name_first = name_ids.map_or(0, |n| n.attribute);
    write_frame(w, &f, face_ids[0], body_attributes.first(name_first));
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
        } else if i == 1 {
            fields.push(("attributes_groups", p(face_attributes.first(0))));
        }
        w.node(base_node(node::FACE, face_ids[i], &fields));
        w.node(base_node(
            node::LOOP,
            loop_ids[i],
            &[("fin", p(fin_ids[i][0])), ("face", p(face_ids[i]))],
        ));
        if i == 0 && extras.foreign_face {
            w.node(base_node(
                node::PE_SURF,
                plane_ids[i],
                &[
                    ("owner", p(face_ids[i])),
                    ("sense", c(b'+')),
                    ("type", c(b'E')),
                ],
            ));
        } else {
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
        }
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
    if let (Some(n), Some(name)) = (name_ids, extras.name) {
        n.write(w, f.body, name);
    }
    body_attributes.write(w, f.body, extras.body_attributes, name_first);
    face_attributes.write(w, face_ids[1], extras.face_attributes, 0);
    f.body
}

/// The nodes of a name attribute (`SDL/TYSA_NAME`): the attribute, its
/// definition, the definition's name and the characters.
#[derive(Clone, Copy)]
struct NameIds {
    attribute: u32,
    definition: u32,
    identifier: u32,
    values: u32,
}

impl NameIds {
    fn new(ids: &mut Ids) -> NameIds {
        NameIds {
            attribute: ids.next(),
            definition: ids.next(),
            identifier: ids.next(),
            values: ids.next(),
        }
    }

    /// Writes the attribute naming `owner` `name`.
    fn write(self, w: &mut Writer, owner: u32, name: &str) {
        w.node(base_node(
            node::ATTRIBUTE,
            self.attribute,
            &[
                ("definition", p(self.definition)),
                ("owner", p(owner)),
                ("fields", Value::Ptrs(vec![self.values])),
            ],
        ));
        w.node(base_node(
            node::ATTRIB_DEF,
            self.definition,
            &[
                ("identifier", p(self.identifier)),
                ("type_id", Value::Int(8017)),
                ("fields", Value::Ints(vec![3])),
            ],
        ));
        w.node(base_node(
            node::ATT_DEF_ID,
            self.identifier,
            &[("string", Value::Text(crate::assembly::NAME.into()))],
        ));
        w.node(base_node(
            node::CHAR_VALUES,
            self.values,
            &[("values", Value::Text(name.into()))],
        ));
    }
}

/// The cube as an XT file (mitcad#5979): the text form (`.x_t`) or neutral
/// binary (`.x_b`), after the block of `**`-lines a file begins with.
pub fn cube_file(size: f64, text: bool) -> Vec<u8> {
    let mut w = if text {
        Writer::text_part()
    } else {
        Writer::part(true)
    };
    cube_nodes(&mut w, &mut Ids(0), size, false, Extras::default());
    w.finish_file()
}

/// [`version_13_cube`] as an XT file in the text form, whose header has no
/// user field size (mitcad#6693): the block of `**`-lines gives it,
/// `user_fields`, and so many follow each node of a type that has them.
pub fn version_13_cube_file(size: f64, user_fields: u32) -> Vec<u8> {
    let mut w = Writer::version_13_text_part(user_fields);
    cube_nodes(&mut w, &mut Ids(0), size, false, Extras::default());
    w.finish_file()
}

/// The cube as an XT file whose first face lies on foreign geometry,
/// which the converter does not read (mitcad#5979).
pub fn foreign_face_cube_file(size: f64, text: bool) -> Vec<u8> {
    let mut w = if text {
        Writer::text_part()
    } else {
        Writer::part(true)
    };
    let extras = Extras {
        foreign_face: true,
        ..Extras::default()
    };
    cube_nodes(&mut w, &mut Ids(0), size, false, extras);
    w.finish_file()
}

/// The cylinder as an XT file (mitcad#5979), as [`cube_file`].
pub fn cylinder_file(radius: f64, height: f64, text: bool) -> Vec<u8> {
    let mut w = if text {
        Writer::text_part()
    } else {
        Writer::part(true)
    };
    cylinder_nodes(&mut w, &mut Ids(0), radius, height, false);
    w.finish_file()
}

/// The placements of [`assembly_file`]'s two instances, in model units
/// (metres), rows of `[m0, m1, m2, t]` (`p' = M p + t`): the first 100 mm
/// along x; the second a quarter turn about z, 50 mm along y and 20 mm up.
pub const ASSEMBLY_PLACEMENTS: [[[f64; 4]; 3]; 2] = [
    [
        [1.0, 0.0, 0.0, 0.1],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ],
    [
        [0.0, -1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0, 0.05],
        [0.0, 0.0, 1.0, 0.02],
    ],
];

/// An assembly as an XT file (mitcad#5979): its root an assembly named
/// `Frame` with two instances of one part, a 10 mm cube named `Block`
/// (one face red), at [`ASSEMBLY_PLACEMENTS`].
pub fn assembly_file(text: bool) -> Vec<u8> {
    let mut w = if text {
        Writer::text_part()
    } else {
        Writer::part(true)
    };
    let mut ids = Ids(0);
    let assembly = ids.next();
    let instances = [ids.next(), ids.next()];
    let transforms = [ids.next(), ids.next()];
    let name = NameIds::new(&mut ids);
    let body_first = ids.0 + 1;
    w.node(base_node(
        node::ASSEMBLY,
        assembly,
        &[
            ("highest_node_id", Value::Int(100)),
            ("attributes_groups", p(name.attribute)),
            ("res_size", Value::Real(1000.0)),
            ("res_linear", Value::Real(1e-8)),
            ("state", Value::Int(1)),
            ("type", Value::Int(1)),
            ("sub_instance", p(instances[0])),
        ],
    ));
    for (k, (&instance, &transform)) in instances.iter().zip(&transforms).enumerate() {
        let other = instances[1 - k];
        w.node(base_node(
            node::INSTANCE,
            instance,
            &[
                ("node_id", Value::Int(i64::from(instance))),
                ("type", Value::Int(1)),
                ("part", p(body_first)),
                ("transform", p(transform)),
                ("assembly", p(assembly)),
                ("next_in_part", p(if k == 0 { other } else { 0 })),
                ("prev_in_part", p(if k == 1 { other } else { 0 })),
                ("next_of_part", p(if k == 0 { other } else { 0 })),
                ("prev_of_part", p(if k == 1 { other } else { 0 })),
            ],
        ));
        let rows = ASSEMBLY_PLACEMENTS[k];
        let rotation: Vec<f64> = rows.iter().flat_map(|r| r[..3].to_vec()).collect();
        w.node(base_node(
            node::TRANSFORM,
            transform,
            &[
                ("node_id", Value::Int(i64::from(transform))),
                ("owner", p(instance)),
                ("rotation_matrix", Value::Reals(rotation)),
                (
                    "translation_vector",
                    v([rows[0][3], rows[1][3], rows[2][3]]),
                ),
                ("scale", Value::Real(1.0)),
                ("flag", Value::Int(if k == 0 { 1 } else { 3 })),
                ("perspective_vector", v([0.0; 3])),
            ],
        ));
    }
    name.write(&mut w, assembly, "Frame");
    let extras = Extras {
        name: Some("Block"),
        ..Extras::default()
    };
    let body = cube_nodes(&mut w, &mut ids, 0.01, false, extras);
    debug_assert_eq!(body, body_first);
    w.finish_file()
}

/// A cylinder of `radius` and `height` metres on the xy plane about z:
/// its circular edges are ring edges.
pub fn cylinder(radius: f64, height: f64, partition: bool) -> Vec<u8> {
    let mut w = if partition {
        Writer::partition(true)
    } else {
        Writer::part(true)
    };
    cylinder_nodes(&mut w, &mut Ids(0), radius, height, partition);
    w.finish()
}

/// The cylinder's nodes, their indices from `ids` on.
fn cylinder_nodes(w: &mut Writer, ids: &mut Ids, radius: f64, height: f64, partition: bool) {
    let f = frame(ids, partition);
    let [bottom, top, side] = [ids.next(), ids.next(), ids.next()];
    let [bottom_loop, top_loop, side_bottom_loop, side_top_loop] =
        [ids.next(), ids.next(), ids.next(), ids.next()];
    let [bottom_plane, top_plane, wall] = [ids.next(), ids.next(), ids.next()];
    let [bottom_edge, top_edge] = [ids.next(), ids.next()];
    let [bottom_circle, top_circle] = [ids.next(), ids.next()];
    let [fin_bottom, fin_side_bottom, fin_top, fin_side_top] =
        [ids.next(), ids.next(), ids.next(), ids.next()];
    write_frame(w, &f, bottom, 0);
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
}

/// The cube as an XT file in neutral binary (a partition or a part) whose
/// body, and whose +x face, carry `body` and `face`: the attributes another
/// format gives them (mitcad#6766).
pub fn cube_with_attributes(
    size: f64,
    partition: bool,
    body: &[Attribute],
    face: &[Attribute],
) -> Vec<u8> {
    let mut w = if partition {
        Writer::partition(true)
    } else {
        Writer::part(true)
    };
    let extras = Extras {
        body_attributes: body,
        face_attributes: face,
        ..Extras::default()
    };
    cube_nodes(&mut w, &mut Ids(0), size, partition, extras);
    w.finish_file()
}

/// A square of `size` metres on the xy plane from the origin, a surface
/// body of one face, as an XT part file whose body carries `attributes`
/// (mitcad#6766).
pub fn square_with_attributes(size: f64, attributes: &[Attribute]) -> Vec<u8> {
    let mut w = Writer::part(true);
    let mut ids = Ids(0);
    let [body, region, shell, face, face_loop, plane] = std::array::from_fn(|_| ids.next());
    let edges: [u32; 4] = std::array::from_fn(|_| ids.next());
    let lines: [u32; 4] = std::array::from_fn(|_| ids.next());
    let vertices: [u32; 4] = std::array::from_fn(|_| ids.next());
    let points: [u32; 4] = std::array::from_fn(|_| ids.next());
    // Each edge's fin in the face's loop, and the one on no face.
    let fins: [u32; 4] = std::array::from_fn(|_| ids.next());
    let free: [u32; 4] = std::array::from_fn(|_| ids.next());
    let attribute_ids = AttributeIds::new(&mut ids, attributes);
    let corners = [
        [0.0, 0.0, 0.0],
        [size, 0.0, 0.0],
        [size, size, 0.0],
        [0.0, size, 0.0],
    ];
    w.node(base_node(
        node::BODY,
        body,
        &[
            ("body_type", Value::Int(3)),
            ("region", p(region)),
            ("attributes_groups", p(attribute_ids.first(0))),
        ],
    ));
    w.node(base_node(
        node::REGION,
        region,
        &[("body", p(body)), ("shell", p(shell)), ("type", c(b'V'))],
    ));
    w.node(base_node(
        node::SHELL,
        shell,
        &[
            ("body", p(body)),
            ("region", p(region)),
            ("face", p(face)),
            ("front_face", p(face)),
        ],
    ));
    w.node(base_node(
        node::FACE,
        face,
        &[
            ("loop", p(face_loop)),
            ("shell", p(shell)),
            ("front_shell", p(shell)),
            ("surface", p(plane)),
            ("sense", c(b'+')),
        ],
    ));
    w.node(base_node(
        node::LOOP,
        face_loop,
        &[("fin", p(fins[0])), ("face", p(face))],
    ));
    w.node(base_node(
        node::PLANE,
        plane,
        &[
            ("owner", p(face)),
            ("sense", c(b'+')),
            ("pvec", v([0.0; 3])),
            ("normal", v([0.0, 0.0, 1.0])),
            ("x_axis", v([1.0, 0.0, 0.0])),
        ],
    ));
    for i in 0..4 {
        let next = (i + 1) % 4;
        w.node(base_node(
            node::FIN,
            fins[i],
            &[
                ("loop", p(face_loop)),
                ("forward", p(fins[next])),
                ("backward", p(fins[(i + 3) % 4])),
                ("vertex", p(vertices[next])),
                ("other", p(free[i])),
                ("edge", p(edges[i])),
                ("sense", c(b'+')),
            ],
        ));
        w.node(base_node(
            node::FIN,
            free[i],
            &[
                ("vertex", p(vertices[i])),
                ("other", p(fins[i])),
                ("edge", p(edges[i])),
                ("sense", c(b'-')),
            ],
        ));
        w.node(base_node(
            node::EDGE,
            edges[i],
            &[
                ("fin", p(fins[i])),
                ("curve", p(lines[i])),
                ("owner", p(body)),
            ],
        ));
        let (a, b) = (corners[i], corners[next]);
        w.node(base_node(
            node::LINE,
            lines[i],
            &[
                ("owner", p(edges[i])),
                ("sense", c(b'+')),
                ("pvec", v(a)),
                (
                    "direction",
                    v(std::array::from_fn(|k| (b[k] - a[k]) / size)),
                ),
            ],
        ));
        w.node(base_node(
            node::VERTEX,
            vertices[i],
            &[("point", p(points[i])), ("owner", p(body))],
        ));
        w.node(base_node(
            node::POINT,
            points[i],
            &[("owner", p(vertices[i])), ("pvec", v(a))],
        ));
    }
    attribute_ids.write(&mut w, body, attributes, 0);
    w.finish_file()
}
