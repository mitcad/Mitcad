// SPDX-License-Identifier: MIT
//! A writer of neutral binary XT data, for tests: the header, nodes of the
//! base schema by field name, and raw values for schema differences and
//! damaged data. [`crate::testdata`] builds bodies with it.

use crate::read::Value;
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

impl Writer {
    /// A part file's header: the base schema itself, or a version 25
    /// schema embedded against it (`embedded`), whose BODY appends the
    /// fields of the newer versions.
    pub fn part(embedded: bool) -> Writer {
        Writer::with_text(
            ": TRANSMIT FILE created by modeller version 2501213",
            embedded.then_some("SCH_2501213_25001_13006"),
        )
    }

    /// A partition file's header.
    pub fn partition(embedded: bool) -> Writer {
        Writer::with_text(
            ": TRANSMIT FILE (partition) created by modeller version 2501213",
            embedded.then_some("SCH_2501213_25001_13006"),
        )
    }

    /// A part file's header as modeller version 13 wrote it: the base
    /// schema, not embedded (mitcad#2929).
    pub fn version_13_part() -> Writer {
        Writer::with_text(": TRANSMIT FILE created by modeller version 1300243", None)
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
        );
        w.body_appended = false;
        w
    }

    fn with_text(text: &str, embedded: Option<&str>) -> Writer {
        let mut w = Writer {
            embedded: embedded.is_some(),
            body_appended: embedded.is_some(),
            ..Writer::default()
        };
        w.out.extend_from_slice(b"PS\0\0");
        w.raw_i16(i16::try_from(text.len()).expect("a short text"));
        w.out.extend_from_slice(text.as_bytes());
        let schema = embedded.unwrap_or("SCH_1300000_13006");
        w.raw_i32(i32::try_from(schema.len()).expect("a short name"));
        w.out.extend_from_slice(schema.as_bytes());
        if embedded.is_some() {
            w.raw_i16(240);
        }
        w.raw_i32(0);
        w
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

    /// A pointer index or positive count.
    pub fn ptr(&mut self, v: u32) {
        if v < 32767 {
            self.raw_i16(i16::try_from(v + 1).expect("below 32767"));
        } else {
            let r = i16::try_from(v % 32767 + 1).expect("a remainder");
            self.raw_i16(-r);
            self.raw_i16(i16::try_from(v / 32767).expect("a quotient below 32768"));
        }
    }

    pub fn short_string(&mut self, s: &str) {
        self.raw_u8(u8::try_from(s.len()).expect("a short string"));
        self.out.extend_from_slice(s.as_bytes());
    }

    /// A field as schema differences describe it (without the transmit
    /// flag of a variable-length field, which the caller writes).
    pub fn field_description(&mut self, name: &str, ptr_class: i16, n_elts: u32, code: &str) {
        self.short_string(name);
        self.raw_i16(ptr_class);
        self.ptr(n_elts);
        if ptr_class == 0 {
            self.short_string(code);
        }
    }

    fn element(&mut self, ty: FieldType, v: Option<&Value>) {
        match ty {
            FieldType::Byte | FieldType::Char | FieldType::Logical => {
                let x = match v {
                    Some(Value::Int(x)) => *x,
                    _ => 0,
                };
                self.raw_u8(u8::try_from(x).unwrap_or(0));
            }
            FieldType::Short | FieldType::Unicode => {
                let x = match v {
                    Some(Value::Int(x)) => *x,
                    _ => 0,
                };
                self.raw_i16(i16::try_from(x).unwrap_or(0));
            }
            FieldType::Int | FieldType::Tag => {
                let x = match v {
                    Some(Value::Int(x)) => *x,
                    _ => 0,
                };
                self.raw_i32(i32::try_from(x).unwrap_or(0));
            }
            FieldType::Pointer => self.ptr(match v {
                Some(Value::Ptr(p)) => *p,
                _ => 0,
            }),
            FieldType::Real => self.raw_f64(match v {
                Some(Value::Real(x)) => *x,
                _ => crate::read::NULL_REAL,
            }),
            FieldType::Interval => {
                for k in 0..2 {
                    self.raw_f64(match v {
                        Some(Value::Reals(x)) => x.get(k).copied().unwrap_or(0.0),
                        _ => crate::read::NULL_REAL,
                    });
                }
            }
            FieldType::Box => {
                for k in 0..6 {
                    self.raw_f64(match v {
                        Some(Value::Reals(x)) => x.get(k).copied().unwrap_or(0.0),
                        _ => crate::read::NULL_REAL,
                    });
                }
            }
            FieldType::Vector | FieldType::Hvec => {
                let x = match v {
                    Some(Value::Vector(x)) => *x,
                    _ => [crate::read::NULL_REAL; 3],
                };
                for c in x {
                    self.raw_f64(c);
                }
            }
        }
    }

    /// The elements of an array value.
    fn array(&mut self, ty: FieldType, v: Option<&Value>, n: usize) {
        match v {
            Some(Value::Text(t)) => {
                let b = t.as_bytes();
                for k in 0..n {
                    self.raw_u8(b.get(k).copied().unwrap_or(0));
                }
            }
            Some(Value::Reals(x)) if ty == FieldType::Real => {
                for k in 0..n {
                    self.raw_f64(x.get(k).copied().unwrap_or(0.0));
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
        self.raw_i16(i16::try_from(node.node_type).expect("a node type"));
        if self.embedded && !self.types.contains(&node.node_type) {
            if appended {
                self.raw_u8(u8::try_from(s.fields.len()).expect("a field count"));
                for _ in 0..base_fields {
                    self.raw_u8(b'C');
                }
                for (name, code, class) in schema::BODY_APPENDED {
                    self.raw_u8(b'A');
                    self.field_description(name, *class, 0, code);
                }
                self.raw_u8(b'Z');
            } else {
                self.raw_u8(0xff);
            }
        }
        let variable = s.variable().then(|| {
            let last = &s.fields[s.fields.len() - 1];
            Writer::length(get(&last.name))
        });
        if let Some(n) = variable {
            self.raw_i32(i32::try_from(n).expect("a length"));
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
        self.types.push(node.node_type);
    }

    /// The bytes written so far.
    pub fn bytes(&self) -> Vec<u8> {
        self.out.clone()
    }

    /// The data with its terminator.
    pub fn finish(mut self) -> Vec<u8> {
        self.raw_i16(1);
        self.ptr(0);
        self.out
    }
}
