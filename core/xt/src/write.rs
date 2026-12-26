// SPDX-License-Identifier: MIT
//! A writer of XT data, for tests: neutral binary or the text form
//! (mitcad#5979), the header, nodes of the base schema by field name, and
//! raw values for schema differences and damaged data. [`crate::testdata`]
//! builds bodies with it.

use crate::read::{NULL_REAL, Value, is_null};
use crate::schema::{self, FieldType};

/// XT bytes being written.
#[derive(Default)]
pub struct Writer {
    out: Vec<u8>,
    /// The file embeds its schema: the first node of each type says how
    /// its schema differs from the base (here: not at all).
    embedded: bool,
    /// The node types written so far.
    types: Vec<u16>,
    /// With an embedded schema, the BODY appends the fields later versions
    /// have ([`schema::BODY_APPENDED`]), as files of versions 24 to 35 do;
    /// else it is written as the base's (the byte 255).
    body_appended: bool,
    /// The text form: every number as text followed by a space, a
    /// character or a logical as one character, pointers as their values.
    text: bool,
    /// The integers written after each node of a type that has user fields,
    /// which the block of `**`-lines gives as the file's `USFLD_SIZE`.
    user_fields: u32,
}

/// A node of the base schema: its type, index and the values of the
/// fields named (the others zero, null pointers, unset doubles).
pub struct BaseNode {
    pub node_type: u16,
    pub index: u32,
    pub values: Vec<(String, Value)>,
}

/// A base-schema node from field names and values.
pub fn base_node(node_type: u16, index: u32, values: &[(&str, Value)]) -> BaseNode {
    BaseNode {
        node_type,
        index,
        values: values
            .iter()
            .map(|(n, v)| ((*n).to_owned(), v.clone()))
            .collect(),
    }
}

/// The block of `**`-lines an application writes before an XT file's data
/// (the reader takes from it only the user field size of a text form
/// without an embedded schema).
fn header_block(text: bool, user_fields: u32) -> Vec<u8> {
    let mut b = String::new();
    b.push_str(
        "**ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz**************************\n",
    );
    b.push_str(if text {
        "**PART1;FORMAT=text;GUISE=transmit;\n"
    } else {
        "**PART1;FORMAT=binary;GUISE=transmit;\n"
    });
    b.push_str(&format!("**PART2;USFLD_SIZE={user_fields};\n**PART3;\n"));
    b.push_str("**END_OF_HEADER");
    b.push_str(&"*".repeat(65));
    b.push('\n');
    b.into_bytes()
}

/// Text data cut into records of 80 characters, as the format's writer
/// cuts it: where a record would end in a space, it ends before it and the
/// next begins with it.
fn records(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 79 + 1);
    let mut i = 0;
    while i < data.len() {
        let mut end = (i + 80).min(data.len());
        if end - i == 80 && data[end - 1] == b' ' {
            end -= 1;
        }
        out.extend_from_slice(&data[i..end]);
        out.push(b'\n');
        i = end;
    }
    out
}

impl Writer {
    /// A part file's header: the base schema itself, or a version 25
    /// schema embedded against it (`embedded`), whose BODY appends the
    /// fields of the newer versions.
    pub fn part(embedded: bool) -> Writer {
        Writer::with_text(
            ": TRANSMIT FILE created by modeller version 2501213",
            embedded.then_some("SCH_2501213_25001_13006"),
            false,
        )
    }

    /// A part file's header in the text form (`.x_t`, mitcad#5979), its
    /// version 25 schema embedded.
    pub fn text_part() -> Writer {
        Writer::with_text(
            ": TRANSMIT FILE created by modeller version 2501213",
            Some("SCH_2501213_25001_13006"),
            true,
        )
    }

    /// A partition file's header.
    pub fn partition(embedded: bool) -> Writer {
        Writer::with_text(
            ": TRANSMIT FILE (partition) created by modeller version 2501213",
            embedded.then_some("SCH_2501213_25001_13006"),
            false,
        )
    }

    /// The start of a deltas transmit (mitcad#6766): its header, the
    /// partition and its current mark, which `leads_back` from the stored
    /// state or was made after it.
    pub fn deltas(leads_back: bool) -> Vec<u8> {
        let mut w = Writer::with_text(
            ": TRANSMIT FILE (deltas) created by modeller version 2501213",
            Some("SCH_2501213_25001_13006"),
            false,
        );
        // The partition: its index, its current mark, the highest id.
        w.raw_i16(3);
        w.raw_u8(0xff);
        w.ptr(1);
        w.ptr(2);
        w.raw_i32(100);
        // The mark: its index, the marks before, after and beside it, three
        // counts, its change's key and direction, its id.
        w.raw_i16(4);
        w.raw_u8(0xff);
        for index in [2, 3, 0, 0, 0] {
            w.ptr(index);
        }
        for value in [1, 0, 0, 7] {
            w.raw_i32(value);
        }
        w.raw_u8(u8::from(!leads_back));
        w.raw_i32(1);
        w.finish()
    }

    /// A part file's header as modeller version 13 wrote it: the base
    /// schema, not embedded (mitcad#2929).
    pub fn version_13_part() -> Writer {
        Writer::with_text(
            ": TRANSMIT FILE created by modeller version 1300243",
            None,
            false,
        )
    }

    /// [`Writer::version_13_part`] in the text form: its header has no user
    /// field size, the first node follows the schema's name (mitcad#6693).
    /// Each node of a type that has them gets `user_fields` user fields.
    pub fn version_13_text_part(user_fields: u32) -> Writer {
        let mut w = Writer::with_text(
            ": TRANSMIT FILE created by modeller version 1300243",
            None,
            true,
        );
        w.user_fields = user_fields;
        w
    }

    /// A part or partition file's header of a version between 14 and 23
    /// (17 here): the schema embedded against the base, every node type,
    /// the BODY too, equal to the base's (the byte 255 at its first node;
    /// mitcad#4887).
    pub fn version_17(partition: bool) -> Writer {
        let mut w = Writer::with_text(
            if partition {
                ": TRANSMIT FILE (partition) created by modeller version 1700229"
            } else {
                ": TRANSMIT FILE created by modeller version 1700229"
            },
            Some("SCH_1700229_17000_13006"),
            false,
        );
        w.body_appended = false;
        w
    }

    fn with_text(text: &str, embedded: Option<&str>, text_form: bool) -> Writer {
        let mut w = Writer {
            embedded: embedded.is_some(),
            body_appended: embedded.is_some(),
            text: text_form,
            ..Writer::default()
        };
        let schema = embedded.unwrap_or("SCH_1300000_13006");
        if text_form {
            // `T`, each string its length, a space and its characters, then
            // the node types' number and the user field size; without an
            // embedded schema neither, but a space (mitcad#6693).
            w.out.push(b'T');
            w.number(text.len());
            w.out.extend_from_slice(text.as_bytes());
            w.number(schema.len());
            w.out.extend_from_slice(schema.as_bytes());
            if embedded.is_some() {
                w.number(240);
                w.number(0);
            } else {
                w.out.push(b' ');
            }
            return w;
        }
        w.out.extend_from_slice(b"PS\0\0");
        w.raw_i16(i16::try_from(text.len()).expect("a short text"));
        w.out.extend_from_slice(text.as_bytes());
        w.raw_i32(i32::try_from(schema.len()).expect("a short name"));
        w.out.extend_from_slice(schema.as_bytes());
        if embedded.is_some() {
            w.raw_i16(240);
        }
        w.raw_i32(0);
        w
    }

    /// A number in the text form: its digits and a space.
    fn number(&mut self, v: impl std::fmt::Display) {
        self.out.extend_from_slice(format!("{v} ").as_bytes());
    }

    pub fn raw_u8(&mut self, v: u8) {
        self.out.push(v);
    }

    pub fn raw_i16(&mut self, v: i16) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }

    pub fn raw_i32(&mut self, v: i32) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }

    pub fn raw_f64(&mut self, v: f64) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }

    /// A short integer (a node type, a pointer class).
    fn short(&mut self, v: i16) {
        if self.text {
            self.number(v);
        } else {
            self.raw_i16(v);
        }
    }

    /// An integer.
    fn int(&mut self, v: i32) {
        if self.text {
            self.number(v);
        } else {
            self.raw_i32(v);
        }
    }

    /// A count or flag of the schema differences.
    fn small(&mut self, v: u8) {
        if self.text {
            self.number(v);
        } else {
            self.raw_u8(v);
        }
    }

    /// A character: an edit letter of the schema differences, a character
    /// field.
    fn letter(&mut self, c: u8) {
        self.out.push(c);
    }

    /// A logical.
    fn logical(&mut self, v: bool) {
        if self.text {
            self.out.push(if v { b'T' } else { b'F' });
        } else {
            self.raw_u8(u8::from(v));
        }
    }

    /// A double (`?` in the text form when unset).
    fn real(&mut self, v: f64) {
        if !self.text {
            self.raw_f64(v);
        } else if is_null(v) {
            self.out.push(b'?');
        } else {
            self.number(format_args!("{v:e}"));
        }
    }

    /// The doubles of one value (a vector, an interval, a box): in the
    /// text form one `?` when unset.
    fn reals(&mut self, v: &[f64]) {
        if self.text && v.first().is_some_and(|&x| is_null(x)) {
            self.out.push(b'?');
            return;
        }
        for &x in v {
            self.real(x);
        }
    }

    /// A pointer index or positive count.
    pub fn ptr(&mut self, v: u32) {
        if self.text {
            self.number(v);
        } else if v < 32767 {
            self.raw_i16(i16::try_from(v + 1).expect("below 32767"));
        } else {
            let r = i16::try_from(v % 32767 + 1).expect("a remainder");
            self.raw_i16(-r);
            self.raw_i16(i16::try_from(v / 32767).expect("a quotient below 32768"));
        }
    }

    /// The characters of a string (in the text form a backslash and a null
    /// character escaped).
    fn chars(&mut self, s: &[u8]) {
        if !self.text {
            self.out.extend_from_slice(s);
            return;
        }
        for &c in s {
            match c {
                b'\\' => self.out.extend_from_slice(b"\\\\"),
                0 => self.out.extend_from_slice(b"\\0"),
                _ => self.out.push(c),
            }
        }
    }

    pub fn short_string(&mut self, s: &str) {
        if self.text {
            self.number(s.len());
        } else {
            self.raw_u8(u8::try_from(s.len()).expect("a short string"));
        }
        self.chars(s.as_bytes());
    }

    /// A field as schema differences describe it (without the transmit
    /// flag of a variable-length field, which the caller writes).
    pub fn field_description(&mut self, name: &str, ptr_class: i16, n_elts: u32, code: &str) {
        self.short_string(name);
        self.short(ptr_class);
        self.ptr(n_elts);
        if ptr_class == 0 {
            self.short_string(code);
        }
    }

    fn element(&mut self, ty: FieldType, v: Option<&Value>) {
        let int = || match v {
            Some(Value::Int(x)) => *x,
            _ => 0,
        };
        match ty {
            FieldType::Byte => self.small(u8::try_from(int()).unwrap_or(0)),
            // (In both forms the character itself.)
            FieldType::Char => self.letter(u8::try_from(int()).unwrap_or(0)),
            FieldType::Logical => self.logical(int() != 0),
            FieldType::Short | FieldType::Unicode => self.short(i16::try_from(int()).unwrap_or(0)),
            FieldType::Int | FieldType::Tag => self.int(i32::try_from(int()).unwrap_or(0)),
            FieldType::Pointer => self.ptr(match v {
                Some(Value::Ptr(p)) => *p,
                _ => 0,
            }),
            FieldType::Real => self.real(match v {
                Some(Value::Real(x)) => *x,
                _ => NULL_REAL,
            }),
            FieldType::Interval | FieldType::Box => {
                let n = if ty == FieldType::Interval { 2 } else { 6 };
                let x: Vec<f64> = match v {
                    Some(Value::Reals(x)) => {
                        (0..n).map(|k| x.get(k).copied().unwrap_or(0.0)).collect()
                    }
                    _ => vec![NULL_REAL; n],
                };
                self.reals(&x);
            }
            FieldType::Vector | FieldType::Hvec => {
                let x = match v {
                    Some(Value::Vector(x)) => *x,
                    _ => [NULL_REAL; 3],
                };
                self.reals(&x);
            }
        }
    }

    /// The elements of an array value.
    fn array(&mut self, ty: FieldType, v: Option<&Value>, n: usize) {
        match v {
            Some(Value::Text(t)) => {
                let b = t.as_bytes();
                let padded: Vec<u8> = (0..n).map(|k| b.get(k).copied().unwrap_or(0)).collect();
                self.chars(&padded);
            }
            Some(Value::Reals(x)) if ty == FieldType::Real => {
                for k in 0..n {
                    self.real(x.get(k).copied().unwrap_or(0.0));
                }
            }
            Some(Value::Ints(x)) => {
                for k in 0..n {
                    self.element(ty, Some(&Value::Int(x.get(k).copied().unwrap_or(0))));
                }
            }
            Some(Value::Ptrs(x)) => {
                for k in 0..n {
                    self.ptr(x.get(k).copied().unwrap_or(0));
                }
            }
            Some(Value::Vectors(x)) => {
                for k in 0..n {
                    let p = x.get(k).copied().unwrap_or([0.0; 3]);
                    self.element(ty, Some(&Value::Vector(p)));
                }
            }
            _ => {
                for _ in 0..n {
                    self.element(ty, None);
                }
            }
        }
    }

    /// The length of a variable-length value.
    fn length(v: Option<&Value>) -> usize {
        match v {
            Some(Value::Text(t)) => t.len(),
            Some(Value::Reals(x)) => x.len(),
            Some(Value::Ints(x)) => x.len(),
            Some(Value::Ptrs(x)) => x.len(),
            Some(Value::Vectors(x)) => x.len(),
            _ => 0,
        }
    }

    /// A node of the base schema; in a file with an embedded schema the
    /// first node of each type marks its schema as the base's, or, for a
    /// BODY of the newer versions, as the base's with the fields they
    /// append (`C` for each base field, `A` and the description of each
    /// appended one).
    pub fn node(&mut self, node: BaseNode) {
        let mut s = schema::base()
            .get(&node.node_type)
            .expect("a base node type")
            .clone();
        let base_fields = s.fields.len();
        let appended = self.embedded && self.body_appended && node.node_type == schema::node::BODY;
        if appended {
            s.fields
                .extend(
                    schema::BODY_APPENDED
                        .iter()
                        .map(|(name, code, class)| schema::Field {
                            name: (*name).to_owned(),
                            ty: FieldType::from_code(code).expect("a type letter"),
                            n_elts: 0,
                            ptr_class: *class,
                            transmitted: true,
                        }),
                );
        }
        let s = &s;
        let get = |name: &str| node.values.iter().find(|(n, _)| n == name).map(|(_, v)| v);
        self.short(i16::try_from(node.node_type).expect("a node type"));
        if self.embedded && !self.types.contains(&node.node_type) {
            if appended {
                self.small(u8::try_from(s.fields.len()).expect("a field count"));
                for _ in 0..base_fields {
                    self.letter(b'C');
                }
                for (name, code, class) in schema::BODY_APPENDED {
                    self.letter(b'A');
                    self.field_description(name, *class, 0, code);
                }
                self.letter(b'Z');
            } else {
                self.small(0xff);
            }
        }
        let variable = s.variable().then(|| {
            let last = &s.fields[s.fields.len() - 1];
            Writer::length(get(&last.name))
        });
        if let Some(n) = variable {
            self.int(i32::try_from(n).expect("a length"));
        }
        self.ptr(node.index);
        for f in &s.fields {
            let v = get(&f.name);
            match f.n_elts {
                0 => self.element(f.ty, v),
                1 => self.array(f.ty, v, variable.unwrap_or(0)),
                n => self.array(f.ty, v, n as usize),
            }
        }
        if schema::visible(node.node_type) {
            for k in 0..self.user_fields {
                self.int(i32::try_from(k + 1).expect("a small number"));
            }
        }
        self.types.push(node.node_type);
    }

    /// The bytes written so far.
    pub fn bytes(&self) -> Vec<u8> {
        self.out.clone()
    }

    /// The data with its terminator.
    pub fn finish(mut self) -> Vec<u8> {
        self.short(1);
        self.ptr(0);
        self.out
    }

    /// The data with its terminator as an XT file holds it (`.x_t`,
    /// `.x_b`): after the block of `**`-lines an application writes, the
    /// text form cut into records of 80 characters.
    pub fn finish_file(self) -> Vec<u8> {
        let text = self.text;
        let mut file = header_block(text, self.user_fields);
        let data = self.finish();
        if text {
            file.extend(records(&data));
        } else {
            file.extend(data);
        }
        file
    }
}
