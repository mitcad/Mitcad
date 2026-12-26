// SPDX-License-Identifier: MIT
//! XT data: the header, the schemas (the base schema and the differences a
//! file embeds), and the nodes, in neutral binary or the text form
//! (mitcad#5979). Both forms give the same nodes in the same order: one
//! node reading (`Nodes`) on each form's primitives (`Input`); `.x_t` and
//! `.x_b` files may begin with a block of `**`-lines that ends with
//! `**END_OF_HEADER` ([`XtFile::read`]).
//!
//! Neutral binary layout (big-endian): `PS\0\0`; the modeller's text (a short length and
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
//! The text form has the same fields but for one: without an embedded
//! schema (version 13 and before) it gives no user field size, the nodes
//! follow the schema's name and the size is the one the block of
//! `**`-lines gives (mitcad#6693).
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
    /// The form the data was read in.
    pub form: Form,
}

/// The form of XT data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Neutral binary (big-endian, `PS\0\0`): `.x_b` files and the data
    /// `.sldprt` files embed.
    NeutralBinary,
    /// The text form (`T`): `.x_t` files.
    Text,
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
        let mut input = Binary { data, at: 0 };
        let header = input.header()?;
        input.file(header)
    }

    /// Reads an XT file (mitcad#5979): the text form (`.x_t`) or neutral
    /// binary (`.x_b`), with or without the file's header block (the
    /// `**`-lines up to `**END_OF_HEADER`, which an application writes
    /// before the data).
    pub fn read(data: &[u8]) -> Result<XtFile, XtError> {
        let _p = crate::profile::scope("parse");
        let (block, data) = header_block_and_data(data)?;
        if data.first() == Some(&b'T') {
            let mut input = Text::new(data);
            let header = input.header(block)?;
            input.file(header)
        } else {
            let mut input = Binary { data, at: 0 };
            let header = input.header()?;
            input.file(header)
        }
    }
}

/// The header of neutral binary XT data alone: what an import names when
/// the nodes after it do not read (the modeller version).
pub fn header(data: &[u8]) -> Result<Header, XtError> {
    Binary { data, at: 0 }.header()
}

/// The header of an XT file of either form ([`XtFile::read`]) alone.
pub fn file_header(data: &[u8]) -> Result<Header, XtError> {
    let (block, data) = header_block_and_data(data)?;
    if data.first() == Some(&b'T') {
        Text::new(data).header(block)
    } else {
        header(data)
    }
}

/// A file's header block (the lines from `**` to the one of
/// `**END_OF_HEADER`; empty when it has none) and the data after it.
fn header_block_and_data(data: &[u8]) -> Result<(&[u8], &[u8]), XtError> {
    if !data.starts_with(b"**") {
        return Ok((&data[..0], data));
    }
    const END: &[u8] = b"**END_OF_HEADER";
    let at = data
        .windows(END.len())
        .position(|w| w == END)
        .ok_or_else(|| XtError::Invalid("the file's header block does not end".into()))?;
    let line_end = data[at..]
        .iter()
        .position(|&c| c == b'\n')
        .map_or(data.len(), |n| at + n);
    let mut rest = &data[line_end..];
    while let [b'\r' | b'\n', more @ ..] = rest {
        rest = more;
    }
    Ok((&data[..at], rest))
}

/// The user field size a file's header block gives: the `USFLD_SIZE=` of
/// its `**PART2;`, 0 when it has none (mitcad#6693).
fn block_user_field_size(block: &[u8]) -> Result<u32, XtError> {
    let block = latin1(block);
    let part = block.split_once("**PART2;").map_or("", |(_, rest)| rest);
    let part = part.split_once("**PART3;").map_or(part, |(part, _)| part);
    part.split(';')
        .find_map(|field| field.trim().strip_prefix("USFLD_SIZE="))
        .map_or(Ok(0), |size| {
            size.trim()
                .parse::<u32>()
                .map_err(|_| XtError::Invalid("a user field size that does not read".into()))
        })
}

/// The base schema a schema's name gives against (13006 in
/// `SCH_2501213_25001_13006`), when the file embeds its schema.
fn base_schema_of(schema: &str) -> Option<u32> {
    let parts: Vec<&str> = schema.split('_').collect();
    if parts.len() >= 4 {
        parts[3].parse::<u32>().ok()
    } else {
        None
    }
}

/// A header from its fields as the data gives them.
fn header_of(
    form: Form,
    modeller: String,
    schema: String,
    base_schema: Option<u32>,
    user_field_size: u32,
) -> Header {
    let kind = kind_of(&modeller);
    let version = modeller
        .split_whitespace()
        .last()
        .and_then(|v| v.parse::<u32>().ok());
    Header {
        modeller,
        schema,
        kind,
        version,
        base_schema,
        user_field_size,
        form,
    }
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

/// The node types a deltas transmit begins with (mitcad#6766): the
/// partition and its marks.
const PARTITION: i16 = 3;
const PMARK: i16 = 4;

/// Reads the start of a node of `node_type` (in an embedded schema its
/// type is the base's: both types are in every transmit seen).
fn begins(input: &mut Binary<'_>, node_type: i16, embedded: bool) -> Result<(), XtError> {
    if input.i16()? == node_type && (!embedded || input.u8()? == 0xff) {
        Ok(())
    } else {
        Err(XtError::Invalid(
            "the changes do not begin with their marks".into(),
        ))
    }
}

/// Whether the changes of a deltas transmit all lead back from its
/// partition (mitcad#6766): the partition stored beside it is then the
/// model's last state, and the changes only what Undo goes back through.
/// False when changes were made after the stored partition.
///
/// The transmit begins with the partition and its current mark; the mark
/// says which way its own change leads (`delta_is_forward`) and which
/// marks follow it. Reads that start only; the header block of a file
/// (`**`) may come before it.
pub fn deltas_lead_back(data: &[u8]) -> Result<bool, XtError> {
    let (_block, data) = header_block_and_data(data)?;
    let mut input = Binary { data, at: 0 };
    let header = input.header()?;
    if header.kind != TransmitKind::Deltas {
        return Err(XtError::Invalid("not the changes of a partition".into()));
    }
    let embedded = header.base_schema.is_some();
    begins(&mut input, PARTITION, embedded)?;
    let _partition = input.ptr()?;
    let current = input.ptr()?;
    let _highest_id = input.i32()?;
    if current == 0 {
        // No mark: no change was kept.
        return Ok(true);
    }
    begins(&mut input, PMARK, embedded)?;
    if input.ptr()? != current {
        return Err(XtError::Invalid(
            "the changes do not begin with the current mark".into(),
        ));
    }
    let _preceding = input.ptr()?;
    let following = input.ptr()?;
    // The mark's siblings, its three counts and its change's key.
    let _next_sibling = input.ptr()?;
    let _previous_sibling = input.ptr()?;
    input.take(4 * 4)?;
    let forward = input.u8()? != 0;
    Ok(following == 0 && !forward)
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

/// Neutral binary XT data being read.
struct Binary<'a> {
    data: &'a [u8],
    at: usize,
}

impl Binary<'_> {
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
            // (The bare binary form begins with `B`, a typed one with
            // `PS\0\x01` and the machine's description.)
            let why = if magic.starts_with(b"PS\0\x01") || magic.first() == Some(&b'B') {
                "a machine-dependent binary form"
            } else if magic.first() == Some(&b'T') || magic.starts_with(b"**") {
                "the text form"
            } else {
                "no XT header"
            };
            return Err(XtError::NotNeutralBinary(why.into()));
        }
        let n = usize::try_from(self.i16()?)
            .map_err(|_| XtError::Invalid("a negative modeler text length".into()))?;
        let modeller = latin1(self.take(n)?);
        let n = usize::try_from(self.i32()?)
            .map_err(|_| XtError::Invalid("a negative schema name length".into()))?;
        let schema = latin1(self.take(n)?);
        let base_schema = base_schema_of(&schema);
        if base_schema.is_some() {
            // The number of node types: not needed to read the nodes.
            self.i16()?;
        }
        let user_field_size = u32::try_from(self.i32()?)
            .map_err(|_| XtError::Invalid("a negative user field size".into()))?;
        Ok(header_of(
            Form::NeutralBinary,
            modeller,
            schema,
            base_schema,
            user_field_size,
        ))
    }
}

/// The primitives of one form of XT data, neutral binary ([`Binary`]) or
/// text ([`Text`]): what the node reading ([`Nodes`]) and the schema
/// differences, the same in both forms, read with.
trait Input {
    /// Where the reader is: bytes (binary) or characters (text, line
    /// breaks left out) from the data's start.
    fn position(&self) -> usize;
    /// A count or the "same as the base" flag of the schema differences
    /// (binary: a byte; text: a number).
    fn read_small(&mut self) -> Result<u8, XtError>;
    /// An edit letter of the schema differences (`C`, `D`, `I`, `A`, `Z`).
    fn read_letter(&mut self) -> Result<u8, XtError>;
    /// A field description's transmit flag (binary: a byte; text: `T` or
    /// `F`).
    fn read_flag(&mut self) -> Result<bool, XtError>;
    /// A short integer: a node type, a pointer class.
    fn read_short(&mut self) -> Result<i16, XtError>;
    /// An integer: a variable-length node's length.
    fn read_int(&mut self) -> Result<i32, XtError>;
    /// A pointer index or a positive count.
    fn read_ptr(&mut self) -> Result<u32, XtError>;
    /// A short string: its length and its characters.
    fn read_short_string(&mut self) -> Result<String, XtError>;
    /// The `n` integers of a node's user fields.
    fn read_user_fields(&mut self, n: usize) -> Result<(), XtError>;
    /// One element of a field.
    fn read_element(&mut self, ty: FieldType) -> Result<Value, XtError>;
    /// An array field of `n` elements.
    fn read_array(&mut self, ty: FieldType, n: usize) -> Result<Value, XtError>;

    /// A field as the schema differences describe it.
    fn field_description(&mut self) -> Result<Field, XtError> {
        let name = self.read_short_string()?;
        let ptr_class = self.read_short()?;
        let n_elts = self.read_ptr()?;
        let ty = if ptr_class != 0 {
            FieldType::Pointer
        } else {
            let code = self.read_short_string()?;
            FieldType::from_code(&code)
                .ok_or_else(|| XtError::Invalid("a field of an unknown type".into()))?
        };
        let transmitted = if n_elts == 1 { self.read_flag()? } else { true };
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
            let count = usize::from(self.read_small()?);
            let name = self.read_short_string()?;
            let _description = self.read_short_string()?;
            let fields = (0..count)
                .map(|_| self.field_description())
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(NodeSchema { name, fields });
        };
        let count = self.read_small()?;
        if count == 0xff {
            return Ok(base.clone());
        }
        let mut fields = Vec::with_capacity(usize::from(count));
        let mut next_base = 0;
        loop {
            match self.read_letter()? {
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
}

impl Input for Binary<'_> {
    fn position(&self) -> usize {
        self.at
    }

    fn read_small(&mut self) -> Result<u8, XtError> {
        self.u8()
    }

    fn read_letter(&mut self) -> Result<u8, XtError> {
        self.u8()
    }

    fn read_flag(&mut self) -> Result<bool, XtError> {
        Ok(self.u8()? != 0)
    }

    fn read_short(&mut self) -> Result<i16, XtError> {
        self.i16()
    }

    fn read_int(&mut self) -> Result<i32, XtError> {
        self.i32()
    }

    fn read_ptr(&mut self) -> Result<u32, XtError> {
        self.ptr()
    }

    fn read_short_string(&mut self) -> Result<String, XtError> {
        self.short_string()
    }

    fn read_user_fields(&mut self, n: usize) -> Result<(), XtError> {
        self.take(n.saturating_mul(4)).map(|_| ())
    }

    /// One element of a field.
    fn read_element(&mut self, ty: FieldType) -> Result<Value, XtError> {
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
    fn read_array(&mut self, ty: FieldType, n: usize) -> Result<Value, XtError> {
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
}

/// The node reading both forms share, on [`Input`]'s primitives: the
/// schema differences, the nodes and their fields, to the terminator.
trait Nodes: Input {
    fn file(&mut self, header: Header) -> Result<XtFile, XtError> {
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
            let raw = self.read_short()?;
            let node_type = u16::try_from(raw)
                .ok()
                .filter(|t| *t > 0)
                .ok_or_else(|| XtError::Invalid("a node of an invalid type".into()))?;
            if node_type == 1 {
                // The terminator: type 1 and index 0.
                self.read_ptr()?;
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
                let n = self.read_int()?;
                Some(
                    usize::try_from(n)
                        .map_err(|_| XtError::Invalid("a node of a negative length".into()))?,
                )
            } else {
                None
            };
            let index = self.read_ptr()?;
            let fields = s.fields.clone();
            let mut values = Vec::with_capacity(fields.len());
            for f in &fields {
                let v = match f.n_elts {
                    0 => self.read_element(f.ty)?,
                    1 => {
                        if f.transmitted {
                            self.read_array(f.ty, variable.unwrap_or(0))?
                        } else {
                            Value::Absent
                        }
                    }
                    n => self.read_array(f.ty, n as usize)?,
                };
                values.push(v);
            }
            if header.user_field_size > 0 && schema::visible(node_type) {
                self.read_user_fields(header.user_field_size as usize)?;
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
            length: self.position(),
        })
    }
}

impl<T: Input> Nodes for T {}

/// The integer the text form writes as `?` (unset).
const NULL_INT: i64 = -32764;

/// XT data in the text form being read (mitcad#5979): its characters from
/// the `T` flag, line breaks left out (the data is cut into records of
/// about 80 characters wherever it is, inside a number too: the breaks
/// are not significant).
///
/// Every number is followed by one space; a character field (a single
/// character) and a logical (`T` or `F`) are not. An unset number, and an
/// unset vector, interval or box as a whole, is a `?` without a space.
/// Pointers and counts are written as their values (binary adds one). A
/// string is its length, a space and its characters: a header's two, a
/// field description's short strings and every character array (whose
/// length is the node's).
struct Text {
    chars: Vec<u8>,
    at: usize,
}

impl Text {
    fn new(data: &[u8]) -> Text {
        Text {
            chars: data
                .iter()
                .copied()
                .filter(|&c| c != b'\n' && c != b'\r')
                .collect(),
            at: 0,
        }
    }

    fn left(&self) -> usize {
        self.chars.len() - self.at
    }

    fn truncated(&self) -> XtError {
        XtError::Truncated(self.chars.len())
    }

    fn next_char(&mut self) -> Result<u8, XtError> {
        let c = *self.chars.get(self.at).ok_or_else(|| self.truncated())?;
        self.at += 1;
        Ok(c)
    }

    /// Passes over spaces (a separator the writer moved to the next record
    /// is one; a number never begins with one).
    fn skip_spaces(&mut self) {
        while self.chars.get(self.at) == Some(&b' ') {
            self.at += 1;
        }
    }

    /// A number's characters and the space after it; None for `?`.
    fn token(&mut self) -> Result<Option<(usize, usize)>, XtError> {
        self.skip_spaces();
        match self.chars.get(self.at) {
            None => return Err(self.truncated()),
            Some(b'?') => {
                self.at += 1;
                return Ok(None);
            }
            Some(_) => {}
        }
        let start = self.at;
        while self.chars.get(self.at).is_some_and(|&c| c != b' ') {
            self.at += 1;
        }
        let end = self.at;
        if self.at < self.chars.len() {
            self.at += 1;
        }
        Ok(Some((start, end)))
    }

    fn integer(&mut self) -> Result<i64, XtError> {
        let Some((start, end)) = self.token()? else {
            return Ok(NULL_INT);
        };
        std::str::from_utf8(&self.chars[start..end])
            .ok()
            .and_then(|s| s.parse::<i64>().ok())
            .ok_or_else(|| XtError::Invalid("a number that does not read".into()))
    }

    /// A double: written shortest (`1e3`, `.025`, `-.2`, `762e-6`).
    fn real(&mut self) -> Result<f64, XtError> {
        let Some((start, end)) = self.token()? else {
            return Ok(NULL_REAL);
        };
        std::str::from_utf8(&self.chars[start..end])
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
            .ok_or_else(|| XtError::Invalid("a number that does not read".into()))
    }

    /// `n` doubles of one value (a vector, an interval, a box): all unset
    /// when the data gives one `?` for them.
    fn reals(&mut self, n: usize) -> Result<Vec<f64>, XtError> {
        self.skip_spaces();
        if self.chars.get(self.at) == Some(&b'?') {
            self.at += 1;
            return Ok(vec![NULL_REAL; n]);
        }
        (0..n).map(|_| self.real()).collect()
    }

    fn vector(&mut self) -> Result<[f64; 3], XtError> {
        let v = self.reals(3)?;
        Ok([v[0], v[1], v[2]])
    }

    fn count(&mut self) -> Result<usize, XtError> {
        usize::try_from(self.integer()?).map_err(|_| XtError::Invalid("a negative length".into()))
    }

    /// A logical: `T` or `F`.
    fn logical(&mut self) -> Result<bool, XtError> {
        match self.next_char()? {
            b'T' => Ok(true),
            b'F' | b'?' => Ok(false),
            _ => Err(XtError::Invalid(
                "a logical value that is neither true nor false".into(),
            )),
        }
    }

    /// A string of `n` characters, its escapes read as what they stand for:
    /// `\0` a null character, `\n` and `\r` the line breaks, `\\` a
    /// backslash, `\9` nine spaces (the space compression of the format's
    /// version 14).
    fn string(&mut self, n: usize) -> Result<String, XtError> {
        if n / 9 > self.left() {
            return Err(self.truncated());
        }
        let mut s = String::with_capacity(n.min(self.left()));
        let mut count = 0;
        while count < n {
            let c = self.next_char()?;
            if c != b'\\' {
                s.push(char::from(c));
                count += 1;
                continue;
            }
            match self.next_char()? {
                b'0' => s.push('\0'),
                b'n' => s.push('\n'),
                b'r' => s.push('\r'),
                b'9' => {
                    s.push_str("         ");
                    count += 8;
                }
                other => s.push(char::from(other)),
            }
            count += 1;
        }
        Ok(s)
    }

    /// The header; `block` is the file's header block (empty without one).
    fn header(&mut self, block: &[u8]) -> Result<Header, XtError> {
        if self.next_char().ok() != Some(b'T') {
            return Err(XtError::NotNeutralBinary("no XT header".into()));
        }
        let n = self.count()?;
        let modeller = self.string(n)?;
        let n = self.count()?;
        let schema = self.string(n)?;
        let base_schema = base_schema_of(&schema);
        let user_field_size = if base_schema.is_some() {
            // The number of node types: not needed to read the nodes.
            self.integer()?;
            u32::try_from(self.integer()?)
                .map_err(|_| XtError::Invalid("a negative user field size".into()))?
        } else {
            // Without an embedded schema the text form gives no size here
            // (neutral binary does): the first node follows (mitcad#6693).
            block_user_field_size(block)?
        };
        Ok(header_of(
            Form::Text,
            modeller,
            schema,
            base_schema,
            user_field_size,
        ))
    }
}

impl Input for Text {
    fn position(&self) -> usize {
        self.at
    }

    fn read_small(&mut self) -> Result<u8, XtError> {
        u8::try_from(self.integer()?)
            .map_err(|_| XtError::Invalid("a count of the schema out of range".into()))
    }

    fn read_letter(&mut self) -> Result<u8, XtError> {
        self.next_char()
    }

    fn read_flag(&mut self) -> Result<bool, XtError> {
        self.logical()
    }

    fn read_short(&mut self) -> Result<i16, XtError> {
        i16::try_from(self.integer()?)
            .map_err(|_| XtError::Invalid("a short number out of range".into()))
    }

    fn read_int(&mut self) -> Result<i32, XtError> {
        i32::try_from(self.integer()?).map_err(|_| XtError::Invalid("a number out of range".into()))
    }

    fn read_ptr(&mut self) -> Result<u32, XtError> {
        match self.integer()? {
            NULL_INT => Ok(0),
            v => u32::try_from(v).map_err(|_| XtError::Invalid("a negative node index".into())),
        }
    }

    fn read_short_string(&mut self) -> Result<String, XtError> {
        let n = self.count()?;
        self.string(n)
    }

    fn read_user_fields(&mut self, n: usize) -> Result<(), XtError> {
        for _ in 0..n {
            self.integer()?;
        }
        Ok(())
    }

    fn read_element(&mut self, ty: FieldType) -> Result<Value, XtError> {
        Ok(match ty {
            FieldType::Char => Value::Int(i64::from(self.next_char()?)),
            FieldType::Logical => Value::Int(i64::from(self.logical()?)),
            FieldType::Byte
            | FieldType::Short
            | FieldType::Unicode
            | FieldType::Int
            | FieldType::Tag => Value::Int(self.integer()?),
            FieldType::Pointer => Value::Ptr(self.read_ptr()?),
            FieldType::Real => Value::Real(self.real()?),
            FieldType::Interval => Value::Reals(self.reals(2)?),
            FieldType::Vector | FieldType::Hvec => Value::Vector(self.vector()?),
            FieldType::Box => Value::Reals(self.reals(6)?),
        })
    }

    fn read_array(&mut self, ty: FieldType, n: usize) -> Result<Value, XtError> {
        // Every element takes a character at least (a string's nine spaces
        // two).
        if ty != FieldType::Char && n > self.left() {
            return Err(self.truncated());
        }
        Ok(match ty {
            FieldType::Char => Value::Text(self.string(n)?),
            FieldType::Logical => Value::Ints(
                (0..n)
                    .map(|_| self.logical().map(i64::from))
                    .collect::<Result<_, _>>()?,
            ),
            FieldType::Byte
            | FieldType::Short
            | FieldType::Unicode
            | FieldType::Int
            | FieldType::Tag => {
                Value::Ints((0..n).map(|_| self.integer()).collect::<Result<_, _>>()?)
            }
            FieldType::Pointer => {
                Value::Ptrs((0..n).map(|_| self.read_ptr()).collect::<Result<_, _>>()?)
            }
            FieldType::Real => Value::Reals((0..n).map(|_| self.real()).collect::<Result<_, _>>()?),
            FieldType::Interval | FieldType::Box => {
                let per = if ty == FieldType::Interval { 2 } else { 6 };
                let mut all = Vec::with_capacity(n * per);
                for _ in 0..n {
                    all.extend(self.reals(per)?);
                }
                Value::Reals(all)
            }
            FieldType::Vector | FieldType::Hvec => {
                Value::Vectors((0..n).map(|_| self.vector()).collect::<Result<_, _>>()?)
            }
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
            let mut p = Binary {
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
