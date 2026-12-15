// SPDX-License-Identifier: MIT
//! The node schemas of XT data: the field types, and the base schema
//! (`SCH_13006`) that files with embedded schemas describe their own
//! schema against.
//!
//! An XT file's nodes are written field by field in the order of their
//! type's schema. Files written since version 14 name their schema
//! `SCH_<modeller>_<schema>_13006` and carry, at the first node of each
//! type, how that type's fields differ from the base schema's (copied,
//! deleted, inserted and appended fields, [`crate::read`]); the base
//! schema itself is this module's table. It follows the published XT
//! format reference (its April 2008 edition lists the base fields) and was
//! checked by reading every partition of a corpus of 1536 to its
//! terminator: a wrong field type or count throws the reader off at the
//! next node.

use std::collections::HashMap;
use std::sync::OnceLock;

/// The type of a field's elements, by the schema's type letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    /// `u`: unsigned byte.
    Byte,
    /// `c`: a character (a string when it is an array).
    Char,
    /// `l`: logical (a byte, 0 or 1).
    Logical,
    /// `n`: short integer.
    Short,
    /// `w`: a Unicode character (a short).
    Unicode,
    /// `d`: integer.
    Int,
    /// `t`: a tag (an integer).
    Tag,
    /// `p`: a pointer to another node (its index; 0 is none).
    Pointer,
    /// `f`: double.
    Real,
    /// `i`: interval (two doubles).
    Interval,
    /// `v`: vector (three doubles).
    Vector,
    /// `b`: box (six doubles).
    Box,
    /// `h`: a point on an intersection (only its position, three doubles,
    /// is written).
    Hvec,
}

impl FieldType {
    /// The type of a schema type letter.
    pub fn from_code(code: &str) -> Option<FieldType> {
        Some(match code {
            "u" => FieldType::Byte,
            "c" => FieldType::Char,
            "l" => FieldType::Logical,
            "n" => FieldType::Short,
            "w" => FieldType::Unicode,
            "d" => FieldType::Int,
            "t" => FieldType::Tag,
            "p" => FieldType::Pointer,
            "f" => FieldType::Real,
            "i" => FieldType::Interval,
            "v" => FieldType::Vector,
            "b" => FieldType::Box,
            "h" => FieldType::Hvec,
            _ => return None,
        })
    }

    /// Bytes one element takes in neutral binary (a pointer at least two).
    pub fn min_bytes(self) -> usize {
        match self {
            FieldType::Byte | FieldType::Char | FieldType::Logical => 1,
            FieldType::Short | FieldType::Unicode | FieldType::Pointer => 2,
            FieldType::Int | FieldType::Tag => 4,
            FieldType::Real => 8,
            FieldType::Interval => 16,
            FieldType::Vector | FieldType::Hvec => 24,
            FieldType::Box => 48,
        }
    }
}

/// One field of a node type.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: FieldType,
    /// 0: a single value; 1: the variable-length array that ends a node
    /// of variable length; n > 1: an array of n values.
    pub n_elts: u32,
    /// For pointers, the node type or class they may point to (0 for the
    /// base schema's fields, whose classes this table leaves out).
    pub ptr_class: i16,
    /// Whether the field is written (a variable-length field may not be).
    pub transmitted: bool,
}

/// A node type's name and fields.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeSchema {
    pub name: String,
    pub fields: Vec<Field>,
}

impl NodeSchema {
    /// Whether its nodes have a variable-length last field.
    pub fn variable(&self) -> bool {
        self.fields.last().is_some_and(|f| f.n_elts == 1)
    }

    /// The position of a field by name.
    pub fn position(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|f| f.name == name)
    }
}

/// The node types of the base schema with their fields, as
/// `name:type[elements]` (no brackets for a single value, `[1]` for the
/// variable-length field).
const BASE: &[(u16, &str, &str)] = &[
    (
        10,
        "ASSEMBLY",
        "highest_node_id:d attributes_groups:p attribute_chains:p list:p surface:p curve:p point:p \
         key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p type:u \
         sub_instance:p",
    ),
    (
        11,
        "INSTANCE",
        "node_id:d attributes_groups:p type:u part:p transform:p assembly:p next_in_part:p \
         prev_in_part:p next_of_part:p prev_of_part:p",
    ),
    (
        12,
        "BODY",
        "highest_node_id:d attributes_groups:p attribute_chains:p surface:p curve:p point:p key:p \
         res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p body_type:u \
         nom_geom_state:u shell:p boundary_surface:p boundary_curve:p boundary_point:p region:p \
         edge:p vertex:p",
    ),
    (
        13,
        "SHELL",
        "node_id:d attributes_groups:p body:p next:p face:p edge:p vertex:p region:p front_face:p",
    ),
    (
        14,
        "FACE",
        "node_id:d attributes_groups:p tolerance:f next:p previous:p loop:p shell:p surface:p \
         sense:c next_on_surface:p previous_on_surface:p next_front:p previous_front:p \
         front_shell:p",
    ),
    (
        15,
        "LOOP",
        "node_id:d attributes_groups:p fin:p face:p next:p",
    ),
    (
        16,
        "EDGE",
        "node_id:d attributes_groups:p tolerance:f fin:p previous:p next:p curve:p \
         next_on_curve:p previous_on_curve:p owner:p",
    ),
    (
        17,
        "FIN",
        "attributes_groups:p loop:p forward:p backward:p vertex:p other:p edge:p curve:p \
         next_at_vx:p sense:c",
    ),
    (
        18,
        "VERTEX",
        "node_id:d attributes_groups:p fin:p previous:p next:p point:p tolerance:f owner:p",
    ),
    (
        19,
        "REGION",
        "node_id:d attributes_groups:p body:p next:p previous:p shell:p type:c",
    ),
    (
        29,
        "POINT",
        "node_id:d attributes_groups:p owner:p next:p previous:p pvec:v",
    ),
    (
        30,
        "LINE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v \
         direction:v",
    ),
    (
        31,
        "CIRCLE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         centre:v normal:v x_axis:v radius:f",
    ),
    (
        32,
        "ELLIPSE",
        // The sense before the centre, as on every other curve: the
        // reference lists the centre first, but the files' ellipses read
        // so have centres of 1e100 m and senses that are no sign; read
        // sense first, every ellipse of the corpus lies on its edges'
        // vertices.
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         centre:v normal:v x_axis:v major_radius:f minor_radius:f",
    ),
    (
        38,
        "INTERSECTION",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         surface:p[2] chart:p start:p end:p",
    ),
    (
        40,
        "CHART",
        "base_parameter:f base_scale:f chart_count:d chordal_error:f angular_error:f \
         parameter_error:f[2] hvec:h[1]",
    ),
    (41, "LIMIT", "type:c hvec:h[1]"),
    (45, "BSPLINE_VERTICES", "vertices:f[1]"),
    (
        50,
        "PLANE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v \
         normal:v x_axis:v",
    ),
    (
        51,
        "CYLINDER",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v \
         axis:v radius:f x_axis:v",
    ),
    (
        52,
        "CONE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v \
         axis:v radius:f sin_half_angle:f cos_half_angle:f x_axis:v",
    ),
    (
        53,
        "SPHERE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         centre:v radius:f axis:v x_axis:v",
    ),
    (
        54,
        "TORUS",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         centre:v axis:v major_radius:f minor_radius:f x_axis:v",
    ),
    (
        56,
        "BLENDED_EDGE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         blend_type:c surface:p[2] spine:p range:f[2] thumb_weight:f[2] boundary:p[2] start:p \
         end:p",
    ),
    (
        59,
        "BLEND_BOUND",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         boundary:n blend:p",
    ),
    (
        60,
        "OFFSET_SURF",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         check:c true_offset:l surface:p offset:f scale:f",
    ),
    (
        67,
        "SWEPT_SURF",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         section:p sweep:v scale:f",
    ),
    (
        68,
        "SPUN_SURF",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         profile:p base:v axis:v start:v end:v start_param:f end_param:f x_axis:v scale:f",
    ),
    (
        70,
        "LIST",
        "node_id:d owner:p next:p previous:p list_type:d list_length:d block_length:d \
         size_of_entry:d list_block:p finger_block:p finger_index:d notransmit:l",
    ),
    (
        74,
        "POINTER_LIS_BLOCK",
        "n_entries:d next_block:p entries:p[1]",
    ),
    (79, "ATT_DEF_ID", "string:c[1]"),
    (
        80,
        "ATTRIB_DEF",
        "next:p identifier:p type_id:d actions:u[8] field_names:p legal_owners:l[14] fields:u[1]",
    ),
    (
        81,
        "ATTRIBUTE",
        "node_id:d definition:p owner:p next:p previous:p next_of_type:p previous_of_type:p \
         fields:p[1]",
    ),
    (82, "INT_VALUES", "values:d[1]"),
    (83, "REAL_VALUES", "values:f[1]"),
    (84, "CHAR_VALUES", "values:c[1]"),
    (85, "POINT_VALUES", "values:v[1]"),
    (86, "VECTOR_VALUES", "values:v[1]"),
    (87, "AXIS_VALUES", "values:v[1]"),
    (88, "TAG_VALUES", "values:t[1]"),
    (89, "DIRECTION_VALUES", "values:v[1]"),
    (
        90,
        "GROUP",
        "node_id:d attributes_groups:p owner:p next:p previous:p type:u first_member:p",
    ),
    (
        91,
        "MEMBER_OF_GROUP",
        "dummy_node_id:d owning_group:p owner:p next:p previous:p next_member:p \
         previous_member:p",
    ),
    (98, "UNICODE_VALUES", "values:w[1]"),
    (99, "FIELD_NAMES", "names:p[1]"),
    (
        100,
        "TRANSFORM",
        "node_id:d owner:p next:p previous:p rotation_matrix:f[9] translation_vector:v scale:f \
         flag:d perspective_vector:v",
    ),
    (
        101,
        "WORLD",
        "assembly:p attribute:p body:p transform:p surface:p curve:p point:p alive:l \
         attrib_def:p highest_id:d current_id:d",
    ),
    (102, "KEY", "string:c[1]"),
    (
        120,
        "PE_SURF",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         type:c data:p tf:p internal_geom:p[1]",
    ),
    (121, "INT_PE_DATA", "geom_type:d real_array:p int_array:p"),
    (122, "EXT_PE_DATA", "key:p real_array:p int_array:p"),
    (
        124,
        "B_SURFACE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         nurbs:p data:p",
    ),
    (
        125,
        "SURFACE_DATA",
        "original_uint:i original_vint:i extended_uint:i extended_vint:i self_int:u \
         original_u_start:c original_u_end:c original_v_start:c original_v_end:c \
         extended_u_start:c extended_u_end:c extended_v_start:c extended_v_end:c \
         analytic_form_type:c swept_form_type:c spun_form_type:c blend_form_type:c \
         analytic_form:p swept_form:p spun_form:p blend_form:p",
    ),
    (
        126,
        "NURBS_SURF",
        "u_periodic:l v_periodic:l u_degree:n v_degree:n n_u_vertices:d n_v_vertices:d \
         u_knot_type:u v_knot_type:u n_u_knots:d n_v_knots:d rational:l u_closed:l v_closed:l \
         surface_form:u vertex_dim:n bspline_vertices:p u_knot_mult:p v_knot_mult:p u_knots:p \
         v_knots:p",
    ),
    (127, "KNOT_MULT", "mult:n[1]"),
    (128, "KNOT_SET", "knots:f[1]"),
    (
        130,
        "PE_CURVE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         type:c data:p tf:p internal_geom:p[1]",
    ),
    (
        133,
        "TRIMMED_CURVE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         basis_curve:p point_1:v point_2:v parm_1:f parm_2:f",
    ),
    (
        134,
        "B_CURVE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         nurbs:p data:p",
    ),
    (135, "CURVE_DATA", "self_int:u analytic_form:p"),
    (
        136,
        "NURBS_CURVE",
        "degree:n n_vertices:d vertex_dim:n n_knots:d knot_type:u periodic:l closed:l \
         rational:l curve_form:u bspline_vertices:p knot_mult:p knots:p",
    ),
    (
        137,
        "SP_CURVE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c \
         surface:p b_curve:p original:p tolerance_to_original:f",
    ),
    (
        141,
        "GEOMETRIC_OWNER",
        "owner:p next:p previous:p shared_geometry:p",
    ),
    (
        163,
        "HELIX_SU_FORM",
        "axis_pt:v axis_dir:v hand:c turns:i pitch:f gap:f tol:f",
    ),
    (
        184,
        "HELIX_CU_FORM",
        "axis_pt:v axis_dir:v point:v hand:c turns:i pitch:f tol:f",
    ),
];

/// Parses a field list of the table.
fn parse_fields(spec: &str) -> Vec<Field> {
    spec.split_whitespace()
        .map(|item| {
            let (name, ty) = item.split_once(':').expect("name:type");
            let (code, n_elts) = match ty.split_once('[') {
                Some((code, n)) => (
                    code,
                    n.trim_end_matches(']').parse::<u32>().expect("a count"),
                ),
                None => (ty, 0),
            };
            Field {
                name: name.to_owned(),
                ty: FieldType::from_code(code).expect("a type letter"),
                n_elts,
                ptr_class: 0,
                transmitted: true,
            }
        })
        .collect()
}

/// The base schema (`SCH_13006`), by node type.
pub fn base() -> &'static HashMap<u16, NodeSchema> {
    static BASE_SCHEMA: OnceLock<HashMap<u16, NodeSchema>> = OnceLock::new();
    BASE_SCHEMA.get_or_init(|| {
        BASE.iter()
            .map(|(t, name, spec)| {
                (
                    *t,
                    NodeSchema {
                        name: (*name).to_owned(),
                        fields: parse_fields(spec),
                    },
                )
            })
            .collect()
    })
}

/// The fields later modeller versions append to the base schema's BODY
/// (`name`, type letter, pointer class), in their order: the index maps
/// and the schema embedding map. They are not the base's: a file of
/// version 24 to 35 appends them with its schema differences (`A` after
/// the last base field is used), version 13 writes its BODY without them,
/// and a file whose BODY equals the base's (the byte 255 at its first
/// BODY) neither (mitcad#2929, mitcad#4887). The test writer appends them
/// as the newer files do.
pub const BODY_APPENDED: &[(&str, &str, i16)] = &[
    ("index_map_offset", "d", 0),
    ("index_map", "p", 1),
    ("node_id_index_map", "p", 1),
    ("schema_embedding_map", "p", 1),
];

/// Whether modeller version `version` (as the header gives it, 2501213 for
/// 25.01.213) is one whose transmits have been checked to read: version 13
/// (its body streams) and versions 24 to 35 (the corpus's partitions). The
/// format is the same for the others from version 14 on (each embeds its
/// schema against the base), but no transmit of them has been seen; an
/// import names such a version when its data does not read.
pub fn version_checked(version: u32) -> bool {
    let major = major_version(version);
    major == 13 || (24..=35).contains(&major)
}

/// The major modeller version of a header's version number (25 for
/// 2501213).
pub fn major_version(version: u32) -> u32 {
    version / 100_000
}

/// Node types written with user fields when a file has them (the types
/// the format calls visible at its interface).
pub fn visible(node_type: u16) -> bool {
    matches!(
        node_type,
        10..=19
            | 29..=32
            | 38
            | 50..=54
            | 56
            | 60
            | 67
            | 68
            | 70
            | 80
            | 81
            | 90
            | 100
            | 120
            | 124
            | 130
            | 133
            | 134
            | 137
            | 200
            | 201
            | 222
    )
}

/// Node type numbers the converter uses.
pub mod node {
    pub const ASSEMBLY: u16 = 10;
    pub const INSTANCE: u16 = 11;
    pub const BODY: u16 = 12;
    pub const SHELL: u16 = 13;
    pub const FACE: u16 = 14;
    pub const LOOP: u16 = 15;
    pub const EDGE: u16 = 16;
    pub const FIN: u16 = 17;
    pub const VERTEX: u16 = 18;
    pub const REGION: u16 = 19;
    pub const POINT: u16 = 29;
    pub const LINE: u16 = 30;
    pub const CIRCLE: u16 = 31;
    pub const ELLIPSE: u16 = 32;
    pub const INTERSECTION: u16 = 38;
    pub const CHART: u16 = 40;
    pub const LIMIT: u16 = 41;
    pub const BSPLINE_VERTICES: u16 = 45;
    pub const PLANE: u16 = 50;
    pub const CYLINDER: u16 = 51;
    pub const CONE: u16 = 52;
    pub const SPHERE: u16 = 53;
    pub const TORUS: u16 = 54;
    pub const BLENDED_EDGE: u16 = 56;
    pub const BLEND_BOUND: u16 = 59;
    pub const OFFSET_SURF: u16 = 60;
    pub const SWEPT_SURF: u16 = 67;
    pub const SPUN_SURF: u16 = 68;
    pub const LIST: u16 = 70;
    pub const POINTER_LIS_BLOCK: u16 = 74;
    pub const ATT_DEF_ID: u16 = 79;
    pub const ATTRIB_DEF: u16 = 80;
    pub const ATTRIBUTE: u16 = 81;
    pub const INT_VALUES: u16 = 82;
    pub const REAL_VALUES: u16 = 83;
    pub const CHAR_VALUES: u16 = 84;
    pub const TRANSFORM: u16 = 100;
    pub const WORLD: u16 = 101;
    pub const PE_SURF: u16 = 120;
    pub const B_SURFACE: u16 = 124;
    pub const NURBS_SURF: u16 = 126;
    pub const KNOT_MULT: u16 = 127;
    pub const KNOT_SET: u16 = 128;
    pub const PE_CURVE: u16 = 130;
    pub const TRIMMED_CURVE: u16 = 133;
    pub const B_CURVE: u16 = 134;
    pub const NURBS_CURVE: u16 = 136;
    pub const SP_CURVE: u16 = 137;
    pub const PART_XMT_BLOCK: u16 = 176;
    pub const POLYLINE: u16 = 200;
    pub const MESH: u16 = 201;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_base_table_parses_with_known_types() {
        let b = base();
        assert_eq!(b.len(), BASE.len());
        let face = &b[&node::FACE];
        assert_eq!(face.name, "FACE");
        assert_eq!(face.fields.len(), 14);
        assert_eq!(face.position("sense"), Some(8));
        assert!(!face.variable());
        assert!(b[&node::REAL_VALUES].variable());
        // Every curve's sense right after its geometric owner, the
        // ellipse's too (the files' order, not the reference's).
        for curve in [node::LINE, node::CIRCLE, node::ELLIPSE, node::B_CURVE] {
            assert_eq!(b[&curve].position("sense"), Some(6), "{}", b[&curve].name);
        }
        let transform = &b[&node::TRANSFORM];
        assert_eq!(transform.fields[4].n_elts, 9);
        // The base BODY ends at its vertex list: the index maps and the
        // schema embedding map are appended by the files that have them.
        let body = &b[&node::BODY];
        assert_eq!(body.fields.len(), 23);
        assert_eq!(body.fields.last().map(|f| f.name.as_str()), Some("vertex"));
        for (name, _, _) in BODY_APPENDED {
            assert_eq!(body.position(name), None, "{name}");
        }
        // No type repeats a field name (lookups go by name).
        for s in b.values() {
            let mut names: Vec<&str> = s.fields.iter().map(|f| f.name.as_str()).collect();
            names.sort_unstable();
            let before = names.len();
            names.dedup();
            assert_eq!(names.len(), before, "{}", s.name);
        }
    }
}
