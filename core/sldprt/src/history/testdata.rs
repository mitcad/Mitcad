// SPDX-License-Identifier: MIT
//! Feature streams for tests, laid out as the files lay them out (see the
//! module docs of [`super::archive`] and [`super::sketch`]): only the
//! parts the reader looks at are real, the rest is filler.

/// The tag of the name objects' class in the streams written here.
const NAME_TAG: [u8; 2] = [0x44, 0x80];

/// A stream being written.
pub struct Stream {
    pub bytes: Vec<u8>,
    /// Newer files: 8 zero bytes after an entity's double 1.0, an empty
    /// string inside a dimension.
    pub newer: bool,
}

/// A segment of a sketch for [`Stream::sketch`]: start and end point
/// numbers, and for an arc its sense and centre.
pub enum Segment {
    Line(u16, u16),
    Arc(u16, u16, i32, u16),
    /// A centre line (construction geometry).
    CenterLine(u16, u16),
}

impl Stream {
    pub fn new(newer: bool) -> Self {
        Stream {
            bytes: vec![0x11, 0x00],
            newer,
        }
    }

    fn f64(&mut self, v: f64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    fn u16(&mut self, v: u16) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    /// A class declaration.
    pub fn declare(&mut self, class: &str) {
        self.bytes.extend_from_slice(&[0xff, 0xff, 0x01, 0x00]);
        self.u16(u16::try_from(class.len()).expect("short"));
        self.bytes.extend_from_slice(class.as_bytes());
    }

    /// A reference to class `index`.
    pub fn reference(&mut self, index: u16) {
        self.u16(0x8000 | index);
    }

    /// A node's name and code (after its class tag).
    pub fn name(&mut self, name: &str, code: u32) {
        self.named(name, code, 0x16);
    }

    /// A node's name, code and feature id (after its class tag).
    pub fn named(&mut self, name: &str, code: u32, id: u32) {
        self.bytes.extend_from_slice(&NAME_TAG);
        self.bytes.extend_from_slice(&[0xff, 0xfe, 0xff]);
        let units: Vec<u16> = name.encode_utf16().collect();
        self.bytes
            .push(u8::try_from(units.len()).expect("a short name"));
        for u in units {
            self.u16(u);
        }
        self.u32(0);
        self.u32(code);
        self.u32(id);
        self.bytes.extend_from_slice(&[0; 20]);
    }

    /// A dimension node (its class tag written before) with its value.
    pub fn dimension(&mut self, name: &str, value: f64) {
        self.dimension_bytes(name, &value.to_le_bytes());
    }

    /// An integer parameter's node (a pattern's count): its value a u32.
    pub fn integer(&mut self, name: &str, value: u32) {
        self.dimension_bytes(name, &value.to_le_bytes());
    }

    fn dimension_bytes(&mut self, name: &str, value: &[u8]) {
        self.bytes.extend_from_slice(&NAME_TAG);
        self.bytes.extend_from_slice(&[0xff, 0xfe, 0xff]);
        let units: Vec<u16> = name.encode_utf16().collect();
        self.bytes.push(u8::try_from(units.len()).expect("short"));
        for u in units {
            self.u16(u);
        }
        self.u32(0);
        self.u32(0x4000_0000);
        self.u32(0xffff_ffff);
        self.u32(0);
        if self.newer {
            self.bytes.extend_from_slice(&[0xff, 0xfe, 0xff, 0x00]);
        }
        self.u16(0);
        self.bytes.extend_from_slice(value);
        self.bytes.extend_from_slice(&[0; 12]);
    }

    /// A face id a pattern (its id and stamp) made as a copy of face
    /// `face` of the feature `seed` (its id and stamp).
    pub fn face_copy(&mut self, pattern: (u32, u32), seed: (u32, u32), face: u32) {
        self.reference(0x0960);
        self.bytes
            .extend_from_slice(&[0x00, 0x00, 0xc2, 0x83, 0xfb, 0x08]);
        self.u32(pattern.0);
        self.u32(pattern.1);
        self.bytes
            .extend_from_slice(&[0x31, 0x89, 0x00, 0x00, 0xc2, 0x83, 0xfb, 0x08]);
        self.u32(seed.0);
        self.u32(seed.1);
        self.u32(face);
    }

    /// A pattern's direction references after their reverse flags: each
    /// an object whose line block keeps the line (a start and a unit
    /// direction, metres).
    pub fn directions(&mut self, reversed: [bool; 2], lines: &[([f64; 3], [f64; 3])]) {
        self.bytes.push(u8::from(reversed[0]));
        self.bytes.push(u8::from(reversed[1]));
        self.u32(0);
        for (k, (start, direction)) in lines.iter().enumerate() {
            if k > 0 {
                self.bytes.push(0);
            }
            // Its class tag, a reference, a reference `xx 80`, u32 2.
            self.reference(0x09a1);
            self.bytes
                .extend_from_slice(&[0xbb, 0x83, 0x2f, 0x80, 0x02, 0x00, 0x00, 0x00]);
            self.bytes.extend_from_slice(&[0; 40]);
            self.bytes
                .extend_from_slice(&[0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff]);
            self.u32(0);
            self.u32(7000);
            self.f64(0.0);
            self.f64(0.0);
            // The line's length.
            self.f64(0.1);
            for v in start.iter().chain(direction) {
                self.f64(*v);
            }
        }
        self.bytes.extend_from_slice(&[0; 16]);
    }

    /// A line handle (a revolution's axis): the line's number minus one.
    pub fn line_handle(&mut self, line: u32) {
        self.reference(0x0416);
        self.u16(u16::try_from(line - 1).expect("small"));
        self.bytes
            .extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]);
    }

    /// An extrusion's end condition object (a later object of its class):
    /// its type (0 blind, 1 through all, 6 mid-plane) and reverse flag.
    pub fn end_condition(&mut self, kind: u16, reversed: bool) {
        self.end_condition_of(kind, reversed, false);
    }

    /// A blind end condition on both sides of the sketch: the first side's
    /// reverse flag, its byte 2 not set.
    pub fn blind_both_ways(&mut self, reversed: bool) {
        self.end_condition_of(0, reversed, true);
    }

    fn end_condition_of(&mut self, kind: u16, reversed: bool, two_sides: bool) {
        self.reference(0x7e);
        self.u16(0);
        self.u32(u32::from(!two_sides));
        self.u32(0);
        self.u16(u16::from(reversed));
        self.u32(0);
        self.u16(kind);
        self.bytes.extend_from_slice(&[0; 6]);
        self.bytes.extend_from_slice(&[0x18, 0x81, 0, 0]);
    }

    fn entity_head(&mut self, id: u32) {
        self.entity_head_of(id, false);
    }

    /// An entity's number and head; construction geometry (a centre line)
    /// has the line style 4 in its header and the third kind word 2.
    fn entity_head_of(&mut self, id: u32, construction: bool) {
        self.u32(id);
        self.bytes
            .extend_from_slice(&[0xff, 0xff, 0x1f, 0x00, 0x01]);
        self.bytes.extend_from_slice(&[0xff; 4]);
        self.bytes.extend_from_slice(if construction {
            &[0x04, 0x00]
        } else {
            &[0xff, 0xff]
        });
        self.bytes
            .extend_from_slice(&[0xff, 0xff, 0x00, 0x00, 0x80, 0xbf]);
        // To offset 31: a u32, a u16, the kind words, filler.
        self.u32(1);
        self.u16(0);
        self.u16(4);
        self.u16(2);
        self.u16(if construction { 2 } else { 1 });
        self.bytes.extend_from_slice(&[0; 19]);
        self.f64(1.0);
        if self.newer {
            self.bytes.extend_from_slice(&[0; 8]);
        }
    }

    /// A sketch's entities and its plane (`rotation` row by row, `None` for
    /// the front plane's frame without a rotation), metres.
    pub fn sketch(
        &mut self,
        points: &[(f64, f64)],
        segments: &[Segment],
        rotation: Option<[[f64; 3]; 3]>,
        origin: [f64; 3],
    ) {
        for (i, &(x, y)) in points.iter().enumerate() {
            self.entity_head(u32::try_from(i).expect("few") + 1);
            self.u16(0x1e);
            self.f64(x);
            self.f64(y);
            self.u16(0);
            self.u16(0);
            self.bytes.extend_from_slice(&[0xfe, 0xff, 0xff, 0xff]);
            self.bytes.extend_from_slice(&[0; 24]);
        }
        // The sketch's helper segment, which joins no drawn points.
        self.entity_head(0xffff_ffff);
        self.u16(0);
        self.u16(1);
        self.u32(0);
        self.f64(-1.0);
        self.u32(0);
        for (i, s) in segments.iter().enumerate() {
            // The numbers run on from the part's earlier sketches.
            let id = u32::try_from(i).expect("few") + 11;
            self.entity_head_of(id, matches!(s, Segment::CenterLine(..)));
            let (a, b) = match s {
                Segment::Line(a, b) | Segment::CenterLine(a, b) | Segment::Arc(a, b, _, _) => {
                    (*a, *b)
                }
            };
            self.u16(a);
            self.u16(b);
            self.u32(1);
            self.f64(-1.0);
            match s {
                Segment::Line(..) | Segment::CenterLine(..) => {
                    self.u32(0);
                    self.u32(4);
                }
                Segment::Arc(_, _, sense, center) => {
                    self.bytes.extend_from_slice(&sense.to_le_bytes());
                    self.u16(*center);
                    for _ in 0..4 {
                        self.bytes.extend_from_slice(&[0xfe, 0xff, 0xff, 0xff]);
                    }
                    self.bytes.extend_from_slice(&[0, 0, 7, 0, 0, 0]);
                }
            }
        }
        // The plane.
        self.bytes
            .extend_from_slice(&[0x03, 0, 0, 0, 0x12, 0xbb, 0x82, 0x63]);
        self.u16(if rotation.is_some() { 2 } else { 3 });
        self.bytes.extend_from_slice(&[0, 0]);
        match rotation {
            Some(m) => {
                self.bytes.push(1);
                for row in m {
                    for v in row {
                        self.f64(v);
                    }
                }
            }
            None => self.bytes.push(0),
        }
        for v in origin {
            self.f64(v);
        }
        self.f64(1.0);
        self.bytes
            .extend_from_slice(&[0, 0, 0, 4, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]);
        self.u32(0x66);
    }
}

impl Stream {
    /// A feature's own object index as an extrusion keeps it in its data.
    pub fn own_index(&mut self, index: u16) {
        self.bytes.extend_from_slice(&[0; 4]);
        self.u16(index);
        self.bytes.extend_from_slice(&[1, 0, 1, 0, 0, 0]);
        self.u16(index);
        self.bytes.extend_from_slice(&[1, 0, 0, 0]);
    }

    /// A mirror's data after its name: the object indices of the features
    /// it copies, the empty lists after them, filler, and its plane's
    /// geometry block (origin and normal, metres).
    pub fn mirror(&mut self, copied: &[u16], origin: [f64; 3], normal: [f64; 3]) {
        self.bytes.extend_from_slice(&[0; 12]);
        self.reference(0x76);
        self.u16(u16::try_from(copied.len()).expect("few"));
        for &c in copied {
            self.u16(c);
        }
        self.reference(0x76);
        self.u16(0);
        self.bytes
            .extend_from_slice(&[1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0]);
        self.reference(0x76);
        self.u16(0);
        self.bytes.extend_from_slice(&[0; 20]);
        self.bytes
            .extend_from_slice(&[0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff]);
        self.u32(0);
        self.u32(5000);
        self.bytes.extend_from_slice(&[0; 8]);
        for v in [0.2, -0.2, 0.3, -0.3] {
            self.f64(v);
        }
        for v in origin.into_iter().chain(normal) {
            self.f64(v);
        }
        self.bytes.extend_from_slice(&[0; 16]);
    }
}

/// A body as the records of surface features name it
/// ([`super::surface_ops::BodyRef`]): `classes` (a list's count and the tags
/// before it), its class's tag, `kind` (0 a solid, 4 a surface body), its
/// `number`, and a record of its face that the first of `features` made from
/// one the others made.
pub fn body_reference(d: &mut Vec<u8>, classes: &[u8], kind: u32, number: u32, features: &[u32]) {
    const ENTRY: [u8; 8] = [0x6f, 0x84, 0, 0, 0x71, 0x84, 0x73, 0x04];
    let entry = |d: &mut Vec<u8>, feature: u32| {
        d.extend_from_slice(&ENTRY);
        d.extend_from_slice(&feature.to_le_bytes());
        d.extend_from_slice(&0x5210_4421u32.to_le_bytes());
    };
    d.extend_from_slice(classes);
    d.extend_from_slice(&[0xa6, 0x82, 2, 0, 0]);
    for v in [kind, number, number] {
        d.extend_from_slice(&v.to_le_bytes());
    }
    d.extend_from_slice(&[0; 50]);
    d.extend_from_slice(&super::faces::MARKER);
    d.extend_from_slice(&[0, 0]);
    for &f in features {
        entry(d, f);
    }
    // Its place, and a neighbour's entry.
    d.extend_from_slice(&1u32.to_le_bytes());
    entry(d, 7);
    d.extend_from_slice(&[0; 60]);
}

/// The piece a trim's record keeps: the centre of its box, its diagonal
/// (metres) and its number.
pub fn kept_piece(d: &mut Vec<u8>, centre: [f64; 3], diagonal: f64, number: u32) {
    d.extend_from_slice(&[1, 0, 0x84, 0x84, 1, 0, 0, 0]);
    for v in centre.into_iter().chain([diagonal]) {
        d.extend_from_slice(&v.to_le_bytes());
    }
    d.extend_from_slice(&number.to_le_bytes());
    d.extend_from_slice(&[0; 12]);
}

/// A scale's end: whether its factors are alike (1) or not (0), the factors,
/// the word after them and how many bodies follow.
pub fn scale_end(d: &mut Vec<u8>, uniform: u32, factors: [f64; 3], word: u32, bodies: u16) {
    d.extend_from_slice(&uniform.to_le_bytes());
    for f in factors {
        d.extend_from_slice(&f.to_le_bytes());
    }
    d.extend_from_slice(&word.to_le_bytes());
    d.extend_from_slice(&[0, 0]);
    d.extend_from_slice(&bodies.to_le_bytes());
}

/// The top plane's rotation: the sketch's x along x, its y along -z, its
/// normal along y.
pub const TOP: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]];
