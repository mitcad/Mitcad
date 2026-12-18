// SPDX-License-Identifier: MIT
//! Neutral binary XT data: the header, the schemas (the base schema and
//! the differences a file embeds), and the nodes.
//!
//! Layout (big-endian): `PS\0\0`; the modeller's text (a short length and
//! the characters); the schema's name (an int length and the characters);
//! with an embedded schema (`SCH_<modeller>_<schema>_<base>`) the number
//! of node types (a short); the user field size (an int). Then the nodes,
//! each a node type (a short), at the first node of a type its schema
//! differences, for a variable-length type the length (an int), the index
//! (a pointer) and the fields; the node type 1 with index 0 ends them.
//!
//! A pointer, and every count the schema differences give, is written as
//! one short `r` (the value plus one) when the value is below 32767, else
//! as `-(value % 32767 + 1)` and `value / 32767`.
//!
//! The reader checks every length against the bytes that are left, so a
//! damaged file gives an error, never a large allocation or a hang.

use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};

use crate::schema::{self, Field, FieldType, NodeSchema};

/// A hasher for node indices (and other small integer keys): one multiply
/// a word, in place of the standard hasher's keyed rounds. The reader looks
/// nodes, and the exact evaluation its surfaces' data, up by index millions
/// of times while it reads a part of many blends (mitcad#4693); the keys
/// come from the file, a table of them is no target to attack.
#[derive(Clone, Copy, Default)]
pub struct NodeHasher(u64);

impl Hasher for NodeHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }

    fn write_u16(&mut self, i: u16) {
        self.write_u64(u64::from(i));
    }

    fn write_u32(&mut self, i: u32) {
        self.write_u64(u64::from(i));
    }

    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }
}

/// A hash map keyed by node index ([`NodeHasher`]).
pub type NodeMap<K, V> = HashMap<K, V, BuildHasherDefault<NodeHasher>>;

/// Why XT data could not be read.
#[derive(Clone, Debug, PartialEq)]
pub enum XtError {
    /// Not neutral binary XT data (text, a machine-dependent binary form,
    /// or no XT data at all).
    NotNeutralBinary(String),
    /// The data ends inside a node.
    Truncated(usize),
    /// A value outside what the format allows.
    Invalid(String),
}

impl fmt::Display for XtError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            XtError::NotNeutralBinary(why) => write!(f, "not neutral binary XT data ({why})"),
            XtError::Truncated(_) => f.write_str("the XT data ends early"),
            XtError::Invalid(why) => write!(f, "damaged XT data: {why}"),
        }
    }
}

impl std::error::Error for XtError {}

/// What the file holds, by its modeller text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransmitKind {
    /// A part (a body or an assembly).
    Part,
    /// A partition (a world of bodies).
    Partition,
    /// The changes between a partition's marks.
    Deltas,
}

/// The header of XT data.
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    /// The modeller text (`: TRANSMIT FILE created by modeller version
    /// 2501213`).
    pub modeller: String,
    /// The schema's name (`SCH_2501213_25001_13006`).
    pub schema: String,
    pub kind: TransmitKind,
    /// The modeller version number (2501213), when the text ends with one.
    pub version: Option<u32>,
    /// The base schema the file's schema is given against, when it embeds
    /// its schema (13006).
    pub base_schema: Option<u32>,
    pub user_field_size: u32,
}

/// A field's value. Integers of every width are `Int`; arrays keep their
/// element type's form.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    /// A pointer: a node index, 0 for none.
    Ptr(u32),
    Real(f64),
    /// A vector or the position of an hvec.
    Vector([f64; 3]),
    /// An interval or box, or an array of doubles.
    Reals(Vec<f64>),
    Ints(Vec<i64>),
    Ptrs(Vec<u32>),
    Vectors(Vec<[f64; 3]>),
    /// An array of characters.
    Text(String),
    /// A variable-length field that is not written.
    Absent,
}

/// One node: its type, its index and its fields' values in its schema's
/// order.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub node_type: u16,
    pub index: u32,
    pub values: Vec<Value>,
}

/// Parsed XT data.
#[derive(Clone, Debug)]
pub struct XtFile {
    pub header: Header,
    /// Every node in the order of the file.
    pub nodes: Vec<Node>,
    /// The schema of each node type the file uses (by the node hasher: each
    /// field read by name looks its node's schema up here, millions of times
    /// while a part of many blends is read, mitcad#4693).
    pub schemas: NodeMap<u16, NodeSchema>,
    /// Node position in `nodes` by index.
    by_index: NodeMap<u32, usize>,
    /// The bytes the data took (up to the terminator).
    pub length: usize,
}

/// A node with its schema, for reading fields by name.
#[derive(Clone, Copy)]
pub struct NodeRef<'a> {
    pub file: &'a XtFile,
    pub node: &'a Node,
}

/// The value XT uses for an unset double.
pub const NULL_REAL: f64 = -3.14158e13;

/// Whether a double is the format's unset value.
pub fn is_null(v: f64) -> bool {
    (v - NULL_REAL).abs() < 1e6
}

impl<'a> NodeRef<'a> {
    pub fn node_type(&self) -> u16 {
        self.node.node_type
    }

    pub fn index(&self) -> u32 {
        self.node.index
    }

    /// A field's value by name.
    pub fn get(&self, name: &str) -> Option<&'a Value> {
        let schema = self.file.schemas.get(&self.node.node_type)?;
        let at = schema.position(name)?;
        self.node.values.get(at)
    }

    /// A pointer field (None when null or not there).
    pub fn ptr(&self, name: &str) -> Option<u32> {
        match self.get(name)? {
            Value::Ptr(0) => None,
            Value::Ptr(p) => Some(*p),
            _ => None,
        }
    }

    /// The node a pointer field points to (None when null, dangling or not
    /// there: an unresolved index counts as null).
    pub fn to(&self, name: &str) -> Option<NodeRef<'a>> {
        self.file.node(self.ptr(name)?)
    }

    pub fn ptrs(&self, name: &str) -> Vec<u32> {
        match self.get(name) {
            Some(Value::Ptrs(p)) => p.clone(),
            Some(Value::Ptr(p)) => vec![*p],
            _ => Vec::new(),
        }
    }

    pub fn int(&self, name: &str) -> Option<i64> {
        match self.get(name)? {
            Value::Int(v) => Some(*v),
            _ => None,
        }
    }

    /// A double field (None when unset).
    pub fn real(&self, name: &str) -> Option<f64> {
        match self.get(name)? {
            Value::Real(v) if !is_null(*v) => Some(*v),
            _ => None,
        }
    }

    /// A vector field (None when unset).
    pub fn vector(&self, name: &str) -> Option<[f64; 3]> {
        match self.get(name)? {
            Value::Vector(v) if !is_null(v[0]) => Some(*v),
            _ => None,
        }
    }

    pub fn reals(&self, name: &str) -> Vec<f64> {
        match self.get(name) {
            Some(Value::Reals(v)) => v.clone(),
            Some(Value::Real(v)) => vec![*v],
            _ => Vec::new(),
        }
    }

    pub fn ints(&self, name: &str) -> Vec<i64> {
        match self.get(name) {
            Some(Value::Ints(v)) => v.clone(),
            Some(Value::Int(v)) => vec![*v],
            _ => Vec::new(),
        }
    }

    pub fn vectors(&self, name: &str) -> Vec<[f64; 3]> {
        match self.get(name) {
            Some(Value::Vectors(v)) => v.clone(),
            Some(Value::Vector(v)) => vec![*v],
            _ => Vec::new(),
        }
    }

    /// A character field as a character.
    pub fn char(&self, name: &str) -> Option<char> {
        match self.get(name)? {
            Value::Int(v) => u8::try_from(*v).ok().map(char::from),
            Value::Text(t) => t.chars().next(),
            _ => None,
        }
    }

    pub fn text(&self, name: &str) -> Option<&'a str> {
        match self.get(name)? {
            Value::Text(t) => Some(t.as_str()),
            _ => None,
        }
    }

    /// The node type's name.
    pub fn type_name(&self) -> &'a str {
        self.file
            .schemas
            .get(&self.node.node_type)
            .map_or("?", |s| s.name.as_str())
    }
}

impl XtFile {
    /// The node of an index.
    pub fn node(&self, index: u32) -> Option<NodeRef<'_>> {
        let at = *self.by_index.get(&index)?;
        Some(NodeRef {
            file: self,
            node: &self.nodes[at],
        })
    }

    /// The nodes of a type, in file order.
    pub fn of_type(&self, node_type: u16) -> impl Iterator<Item = NodeRef<'_>> {
        self.nodes
            .iter()
            .filter(move |n| n.node_type == node_type)
            .map(|node| NodeRef { file: self, node })
    }

    /// The root node (index 1): a body, an assembly, a world.
    pub fn root(&self) -> Option<NodeRef<'_>> {
        self.node(1)
    }

    /// Parses neutral binary XT data (bytes after the end are ignored).
    pub fn parse(data: &[u8]) -> Result<XtFile, XtError> {
        let _p = crate::profile::scope("parse");
        Parser { data, at: 0 }.file()
    }
}

/// The header of neutral binary XT data alone: what an import names when
/// the nodes after it do not read (the modeller version).
pub fn header(data: &[u8]) -> Result<Header, XtError> {
    Parser { data, at: 0 }.header()
}

/// What XT data holds, from its modeller's text alone, the first field of
/// its header (None when it is no neutral binary XT data): a transmit is
/// known even where the rest of its header is not read (one that is to be
/// skipped, a partition's deltas).
pub fn transmit_kind(data: &[u8]) -> Option<TransmitKind> {
    if data.get(..4)? != b"PS\0\0" {
        return None;
    }
    let n = usize::from(u16::from_be_bytes([*data.get(4)?, *data.get(5)?]));
    Some(kind_of(&latin1(data.get(6..6 + n)?)))
}

/// The kind of a transmit from its modeller's text.
fn kind_of(modeller: &str) -> TransmitKind {
    if modeller.contains("(partition)") {
        TransmitKind::Partition
    } else if modeller.contains("(deltas)") {
        TransmitKind::Deltas
    } else {
        TransmitKind::Part
    }
}

/// Most nodes a file may hold; real partitions hold a few hundred thousand.
const MAX_NODES: usize = 50_000_000;

struct Parser<'a> {
    data: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn left(&self) -> usize {
        self.data.len() - self.at
    }

    fn take(&mut self, n: usize) -> Result<&[u8], XtError> {
        if n > self.left() {
            return Err(XtError::Truncated(self.data.len()));
        }
        let s = &self.data[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, XtError> {
        Ok(self.take(1)?[0])
    }

    fn i16(&mut self) -> Result<i16, XtError> {
        let b = self.take(2)?;
        Ok(i16::from_be_bytes([b[0], b[1]]))
    }

    fn i32(&mut self) -> Result<i32, XtError> {
        let b = self.take(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f64(&mut self) -> Result<f64, XtError> {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(f64::from_be_bytes(a))
    }

    fn vector(&mut self) -> Result<[f64; 3], XtError> {
        Ok([self.f64()?, self.f64()?, self.f64()?])
    }

    /// A pointer index or a positive count.
    fn ptr(&mut self) -> Result<u32, XtError> {
        let r = self.i16()?;
        let (q, r) = if r < 0 {
            (i64::from(self.i16()?), -i64::from(r))
        } else {
            (0, i64::from(r))
        };
        let v = q * 32767 + r - 1;
        u32::try_from(v).map_err(|_| XtError::Invalid("a negative node index".into()))
    }

    /// A short string: a byte length and the characters.
    fn short_string(&mut self) -> Result<String, XtError> {
        let n = usize::from(self.u8()?);
        Ok(latin1(self.take(n)?))
    }

    fn header(&mut self) -> Result<Header, XtError> {
        let magic = self
            .take(4)
            .map_err(|_| XtError::NotNeutralBinary("too short".into()))?;
        if magic != b"PS\0\0" {
            let why = if magic.starts_with(b"PS\0\x01") {
                "a machine-dependent binary form"
            } else if magic.first() == Some(&b'T') || magic.starts_with(b"**") {
                "the text form"
            } else {
                "no XT header"
            };
            return Err(XtError::NotNeutralBinary(why.into()));
        }
        let n = usize::try_from(self.i16()?)
            .map_err(|_| XtError::Invalid("a negative modeller text length".into()))?;
        let modeller = latin1(self.take(n)?);
        let n = usize::try_from(self.i32()?)
            .map_err(|_| XtError::Invalid("a negative schema name length".into()))?;
        let schema = latin1(self.take(n)?);
        let parts: Vec<&str> = schema.split('_').collect();
        let base_schema = if parts.len() >= 4 {
            parts[3].parse::<u32>().ok()
        } else {
            None
        };
        if base_schema.is_some() {
            // The number of node types: not needed to read the nodes.
            self.i16()?;
        }
        let user_field_size = u32::try_from(self.i32()?)
            .map_err(|_| XtError::Invalid("a negative user field size".into()))?;
        let kind = kind_of(&modeller);
        let version = modeller
            .split_whitespace()
            .last()
            .and_then(|v| v.parse::<u32>().ok());
        Ok(Header {
            modeller,
            schema,
            kind,
            version,
            base_schema,
            user_field_size,
        })
    }

    /// A field as the schema differences describe it.
    fn field_description(&mut self) -> Result<Field, XtError> {
        let name = self.short_string()?;
        let ptr_class = self.i16()?;
        let n_elts = self.ptr()?;
        let ty = if ptr_class != 0 {
            FieldType::Pointer
        } else {
            let code = self.short_string()?;
            FieldType::from_code(&code)
                .ok_or_else(|| XtError::Invalid("a field of an unknown type".into()))?
        };
        let transmitted = if n_elts == 1 { self.u8()? != 0 } else { true };
        Ok(Field {
            name,
            ty,
            n_elts,
            ptr_class,
            transmitted,
        })
    }

    /// The schema of a node type at its first node in a file with an
    /// embedded schema.
    fn embedded_schema(&mut self, node_type: u16) -> Result<NodeSchema, XtError> {
        let Some(base) = schema::base().get(&node_type) else {
            // A type the base schema does not have: described in full.
            let count = usize::from(self.u8()?);
            let name = self.short_string()?;
            let _description = self.short_string()?;
            let fields = (0..count)
                .map(|_| self.field_description())
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(NodeSchema { name, fields });
        };
        let count = self.u8()?;
        if count == 0xff {
            return Ok(base.clone());
        }
        let mut fields = Vec::with_capacity(usize::from(count));
        let mut next_base = 0;
        loop {
            match self.u8()? {
                b'Z' => break,
                b'C' => {
                    let f = base.fields.get(next_base).ok_or_else(|| {
                        XtError::Invalid(
                            "a node type copies more fields than the base schema has".into(),
                        )
                    })?;
                    fields.push(f.clone());
                    next_base += 1;
                }
                b'D' => next_base += 1,
                b'I' | b'A' => fields.push(self.field_description()?),
                _ => {
                    return Err(XtError::Invalid(
                        "a node type's schema has an unknown edit".into(),
                    ));
                }
            }
            if fields.len() > 255 {
                return Err(XtError::Invalid("a node type has too many fields".into()));
            }
        }
        if fields.len() != usize::from(count) {
            return Err(XtError::Invalid(
                "a node type has another number of fields than its schema says".into(),
            ));
        }
        Ok(NodeSchema {
            name: base.name.clone(),
            fields,
        })
    }

    /// One element of a field.
    fn element(&mut self, ty: FieldType) -> Result<Value, XtError> {
        Ok(match ty {
            FieldType::Byte | FieldType::Char | FieldType::Logical => {
                Value::Int(i64::from(self.u8()?))
            }
            FieldType::Short | FieldType::Unicode => Value::Int(i64::from(self.i16()?)),
            FieldType::Int | FieldType::Tag => Value::Int(i64::from(self.i32()?)),
            FieldType::Pointer => Value::Ptr(self.ptr()?),
            FieldType::Real => Value::Real(self.f64()?),
            FieldType::Interval => Value::Reals(vec![self.f64()?, self.f64()?]),
            FieldType::Vector | FieldType::Hvec => Value::Vector(self.vector()?),
            FieldType::Box => Value::Reals((0..6).map(|_| self.f64()).collect::<Result<_, _>>()?),
        })
    }

    /// An array field of `n` elements.
    fn array(&mut self, ty: FieldType, n: usize) -> Result<Value, XtError> {
        if n.saturating_mul(ty.min_bytes()) > self.left() {
            return Err(XtError::Truncated(self.data.len()));
        }
        Ok(match ty {
            FieldType::Char => Value::Text(latin1(self.take(n)?)),
            FieldType::Byte | FieldType::Logical => {
                Value::Ints(self.take(n)?.iter().map(|&b| i64::from(b)).collect())
            }
            FieldType::Short | FieldType::Unicode => Value::Ints(
                (0..n)
                    .map(|_| self.i16().map(i64::from))
                    .collect::<Result<_, _>>()?,
            ),
            FieldType::Int | FieldType::Tag => Value::Ints(
                (0..n)
                    .map(|_| self.i32().map(i64::from))
                    .collect::<Result<_, _>>()?,
            ),
            FieldType::Pointer => {
                Value::Ptrs((0..n).map(|_| self.ptr()).collect::<Result<_, _>>()?)
            }
            FieldType::Real => Value::Reals((0..n).map(|_| self.f64()).collect::<Result<_, _>>()?),
            FieldType::Interval | FieldType::Box => {
                let per = if ty == FieldType::Interval { 2 } else { 6 };
                Value::Reals((0..n * per).map(|_| self.f64()).collect::<Result<_, _>>()?)
            }
            FieldType::Vector | FieldType::Hvec => {
                Value::Vectors((0..n).map(|_| self.vector()).collect::<Result<_, _>>()?)
            }
        })
    }

    fn file(&mut self) -> Result<XtFile, XtError> {
        let header = self.header()?;
        let embedded = header.base_schema.is_some();
        if !embedded && !header.schema.ends_with("_13006") {
            // Only the base schema itself can be read without the file's
            // schema differences.
            return Err(XtError::Invalid(
                "the file's schema is neither the base schema nor embedded in it".into(),
            ));
        }
        let mut schemas: NodeMap<u16, NodeSchema> = NodeMap::default();
        let mut nodes = Vec::new();
        let mut by_index = NodeMap::default();
        loop {
            let raw = self.i16()?;
            let node_type = u16::try_from(raw)
                .ok()
                .filter(|t| *t > 0)
                .ok_or_else(|| XtError::Invalid("a node of an invalid type".into()))?;
            if node_type == 1 {
                // The terminator: type 1 and index 0.
                self.ptr()?;
                break;
            }
            if let std::collections::hash_map::Entry::Vacant(slot) = schemas.entry(node_type) {
                let s = if embedded {
                    self.embedded_schema(node_type)?
                } else {
                    // Version 13 and before: the base schema itself (its
                    // BODY without the fields later versions append).
                    schema::base().get(&node_type).cloned().ok_or_else(|| {
                        XtError::Invalid("a node of a type the base schema does not have".into())
                    })?
                };
                slot.insert(s);
            }
            let s = &schemas[&node_type];
            let variable = if s.variable() {
                let n = self.i32()?;
                Some(
                    usize::try_from(n)
                        .map_err(|_| XtError::Invalid("a node of a negative length".into()))?,
                )
            } else {
                None
            };
            let index = self.ptr()?;
            let fields = s.fields.clone();
            let mut values = Vec::with_capacity(fields.len());
            for f in &fields {
                let v = match f.n_elts {
                    0 => self.element(f.ty)?,
                    1 => {
                        if f.transmitted {
                            self.array(f.ty, variable.unwrap_or(0))?
                        } else {
                            Value::Absent
                        }
                    }
                    n => self.array(f.ty, n as usize)?,
                };
                values.push(v);
            }
            if header.user_field_size > 0 && schema::visible(node_type) {
                self.take(4 * header.user_field_size as usize)?;
            }
            if by_index.insert(index, nodes.len()).is_some() {
                return Err(XtError::Invalid("two nodes have the same index".into()));
            }
            nodes.push(Node {
                node_type,
                index,
                values,
            });
            if nodes.len() > MAX_NODES {
                return Err(XtError::Invalid("too many nodes".into()));
            }
        }
        Ok(XtFile {
            header,
            nodes,
            schemas,
            by_index,
            length: self.at,
        })
    }
}

fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| char::from(c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write::{Writer, base_node};

    #[test]
    fn pointers_and_counts_round_trip() {
        for v in [0u32, 1, 2, 32765, 32766, 32767, 32768, 70000, 1_000_000] {
            let mut w = Writer::default();
            w.ptr(v);
            let bytes = w.bytes();
            let mut p = Parser {
                data: &bytes,
                at: 0,
            };
            assert_eq!(p.ptr().unwrap(), v);
            assert_eq!(p.at, bytes.len());
        }
    }

    #[test]
    fn a_file_with_the_base_schema_reads_back() {
        let mut w = Writer::part(false);
        w.node(base_node(
            crate::schema::node::POINT,
            2,
            &[
                ("node_id", Value::Int(7)),
                ("pvec", Value::Vector([1.0, 2.0, 3.0])),
            ],
        ));
        w.node(base_node(
            crate::schema::node::REAL_VALUES,
            3,
            &[("values", Value::Reals(vec![0.5, 0.25, 0.125]))],
        ));
        let bytes = w.finish();
        let file = XtFile::parse(&bytes).unwrap();
        assert_eq!(file.header.kind, TransmitKind::Part);
        assert_eq!(file.nodes.len(), 2);
        let p = file.node(2).unwrap();
        assert_eq!(p.type_name(), "POINT");
        assert_eq!(p.int("node_id"), Some(7));
        assert_eq!(p.vector("pvec"), Some([1.0, 2.0, 3.0]));
        assert_eq!(
            file.node(3).unwrap().reals("values"),
            vec![0.5, 0.25, 0.125]
        );
        assert_eq!(file.length, bytes.len());
    }

    #[test]
    fn embedded_schema_edits_are_followed() {
        // A REGION with an appended pointer, as files since version 14
        // write it, and a node type the base schema does not have.
        let mut w = Writer::part(true);
        w.raw_i16(i16::try_from(crate::schema::node::REGION).unwrap());
        w.raw_u8(8);
        for _ in 0..7 {
            w.raw_u8(b'C');
        }
        w.raw_u8(b'A');
        w.field_description("owner", 1040, 0, "");
        w.raw_u8(b'Z');
        w.ptr(2);
        w.raw_i32(5);
        w.ptr(0);
        w.ptr(0);
        w.ptr(0);
        w.ptr(0);
        w.ptr(0);
        w.raw_u8(b'S');
        w.ptr(9);
        // Node type 250, two fields: an int and a variable array of reals.
        w.raw_i16(250);
        w.raw_u8(2);
        w.short_string("NEW_NODE");
        w.short_string("a new node");
        w.field_description("count", 0, 0, "d");
        w.field_description("values", 0, 1, "f");
        w.raw_u8(1);
        w.raw_i32(2);
        w.ptr(3);
        w.raw_i32(42);
        w.raw_f64(1.5);
        w.raw_f64(2.5);
        let bytes = w.finish();
        let file = XtFile::parse(&bytes).unwrap();
        let region = file.node(2).unwrap();
        assert_eq!(region.char("type"), Some('S'));
        assert_eq!(region.ptr("owner"), Some(9));
        assert_eq!(region.int("node_id"), Some(5));
        let new = file.node(3).unwrap();
        assert_eq!(new.type_name(), "NEW_NODE");
        assert_eq!(new.int("count"), Some(42));
        assert_eq!(new.reals("values"), vec![1.5, 2.5]);
    }

    #[test]
    fn damaged_data_gives_errors() {
        assert!(matches!(
            XtFile::parse(b"T51 : TRANSMIT"),
            Err(XtError::NotNeutralBinary(_))
        ));
        let mut w = Writer::part(false);
        w.node(base_node(
            crate::schema::node::REAL_VALUES,
            2,
            &[("values", Value::Reals(vec![1.0; 4]))],
        ));
        let bytes = w.finish();
        for cut in [10, bytes.len() / 2, bytes.len() - 3] {
            assert!(XtFile::parse(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        // A variable length larger than the data is refused before it is
        // allocated.
        let mut w = Writer::part(false);
        w.raw_i16(i16::try_from(crate::schema::node::REAL_VALUES).unwrap());
        w.raw_i32(i32::MAX);
        w.ptr(2);
        let bytes = w.finish();
        assert!(matches!(XtFile::parse(&bytes), Err(XtError::Truncated(_))));
    }
}
