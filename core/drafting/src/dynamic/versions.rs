// SPDX-License-Identifier: MIT
//! A dynamic block's nodes read in each version a drawing keeps them in
//! (mitcad#5230): R2004, R2007, R2010, R2013 and R2018 (`$ACADVER` AC1018
//! to AC1032). The nodes' own data is the same in every version (the
//! layouts of [`super::layout`], read from files of R2010); what differs
//! is the object's frame around it, as `mitcad-dwg` reads every object:
//!
//! | Version | Frame |
//! |---|---|
//! | R2004 | type (BS), the data's size in bits (RL), handle, extended data, reactors, the flag of no extension dictionary; texts inline (T of 8-bit characters) |
//! | R2007 | as R2004, the texts in the string stream at the data's end (16-bit characters) |
//! | R2010 | type (OT); the data's end from the handle stream's size, kept beside the bytes (`{MITCAD_DWG` 90) |
//! | R2013, R2018 | as R2010, one more flag after the extension dictionary's |
//!
//! The handles (owner, reactors, the extension dictionary when there is
//! one, then the node's own) follow the data in every version. A drawing
//! without `$ACADVER` (one made in MitCad) is read as R2010, the version
//! whose files showed the layouts.

use mitcad_dwg::Version;
use mitcad_dwg::bits::BitReader;

use crate::raw::RawObject;
use crate::space::Drafting;

/// An object's bytes as `mitcad-dwg` keeps them: from its type on, and,
/// from R2010 on, the size of its handle stream in bits; the version of
/// their frame when a file of another version names it (`{MITCAD_DWG` 1,
/// MitCad's DXF writer's).
pub(crate) struct Kept {
    bytes: Vec<u8>,
    handle_bits: Option<usize>,
    pub version: Option<Version>,
}

/// An object's kept bytes: its `{MITCAD_DWG` group's 90 (when there is
/// one) and 310s.
pub(crate) fn kept(o: &RawObject) -> Option<Kept> {
    let mut inside = false;
    let mut handle_bits = None;
    let mut version = None;
    let mut hex = String::new();
    for g in &o.groups {
        let value = g.1.trim();
        if g.0 == 102 {
            if inside {
                break;
            }
            inside = value == "{MITCAD_DWG";
            continue;
        }
        if !inside {
            continue;
        }
        match g.0 {
            1 => version = Version::from_id(&value.to_ascii_uppercase()),
            90 => handle_bits = value.parse::<usize>().ok(),
            310 => hex.push_str(value),
            _ => {}
        }
    }
    if hex.is_empty() || !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    Some(Kept {
        bytes,
        handle_bits,
        version,
    })
}

/// A node's frame: its data after the common part (up to its strings),
/// its strings (R2007 on; before, its texts are inline in the data), the
/// handles after its owner, reactors and extension dictionary, and the
/// version it was read in.
pub(crate) struct NodeFrame<'a> {
    pub data: BitReader<'a>,
    pub strings: Option<BitReader<'a>>,
    pub handles: Vec<(u8, u64)>,
    pub version: Version,
}

impl NodeFrame<'_> {
    /// Whether its texts are in its data (before R2007).
    pub fn inline(&self) -> bool {
        self.version < Version::R2007
    }
}

/// The version a drawing keeps its objects' bytes in: its `$ACADVER`,
/// R2010 when it has none or one the reader does not know.
pub(crate) fn version_of(d: &Drafting) -> Version {
    d.header
        .other("$ACADVER")
        .and_then(|v| v.groups.iter().find(|g| g.0 == 1))
        .and_then(|g| Version::from_id(&g.1.trim().to_ascii_uppercase()))
        .unwrap_or(Version::R2010)
}

/// Reads a node's frame in a version; None before R2004 (no dynamic
/// blocks) and for bytes that do not read in the version's frame.
pub(crate) fn node_frame(k: &Kept, v: Version) -> Option<NodeFrame<'_>> {
    if v < Version::R2004 {
        return None;
    }
    let end = k.bytes.len() * 8;
    let mut data = BitReader::at(&k.bytes, v, 0, end);
    data.ot().ok()?;
    let endbit = if v >= Version::R2010 {
        end.checked_sub(k.handle_bits?)?
    } else {
        usize::try_from(data.rl().ok()?).ok()?
    };
    if endbit == 0 || endbit > end {
        return None;
    }
    data.set_end(endbit);
    let own = data.handle(0).ok()?;
    if own.code != 0 {
        return None;
    }
    loop {
        let n = data.bs().ok()? as u16 as usize;
        if n == 0 {
            break;
        }
        data.handle(0).ok()?;
        data.bytes(n).ok()?;
    }
    let reactors = usize::try_from(data.bl().ok()?).ok()?;
    let no_xdictionary = data.bit().ok()?;
    if v >= Version::R2013 {
        data.bit().ok()?;
    }
    let strings = if v >= Version::R2007 {
        let strings = data.string_stream(endbit).ok()?;
        match &strings {
            Some(st) => data.set_end(st.position()),
            None => data.set_end(endbit.checked_sub(1)?),
        }
        strings
    } else {
        None
    };
    let mut r = BitReader::at(&k.bytes, v, endbit, end);
    let mut handles = Vec::new();
    while r.remaining() >= 8 {
        match r.handle(own.handle) {
            Ok(h) => handles.push((h.code, h.handle)),
            Err(_) => break,
        }
    }
    let common = 1 + reactors + usize::from(!no_xdictionary);
    if handles.len() < common {
        return None;
    }
    let handles = handles.split_off(common);
    Some(NodeFrame {
        data,
        strings,
        handles,
        version: v,
    })
}

/// A node's name read from the head of its data, for a version whose
/// texts are inline (the head: BL -1, BL, BL, BS -9999, BL its id, T its
/// name).
pub(crate) fn inline_name(f: &NodeFrame<'_>) -> Option<String> {
    let mut d = f.data.clone();
    if d.bl().ok()? != -1 {
        return None;
    }
    d.bl().ok()?;
    d.bl().ok()?;
    if d.bs().ok()? != -9999 {
        return None;
    }
    d.bl().ok()?;
    d.text8().ok()
}

/// A frame's strings, as many as its string stream holds (none before
/// R2007).
pub(crate) fn strings_of(f: &NodeFrame<'_>) -> Vec<String> {
    let Some(mut r) = f.strings.clone() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while r.remaining() >= 16 {
        match r.text16() {
            Ok(t) => out.push(t),
            Err(_) => break,
        }
    }
    out
}

/// The test fixtures' bytes in each version's frame.
#[cfg(test)]
pub(crate) mod fixture {
    use mitcad_dwg::Version;
    use mitcad_dwg::bits::BitWriter;

    use crate::raw::RawGroup;

    /// An object's kept groups in a version: its bytes from its type on
    /// (`data` after the common part, then from R2007 on the string
    /// stream of `strings`, then the handles after the owner) and, from
    /// R2010 on, its handle stream's size. Before R2007 the texts are
    /// written by `data` itself, inline.
    pub fn object(
        v: Version,
        type_code: u16,
        handle: u64,
        owner: u64,
        data: &dyn Fn(&mut BitWriter),
        strings: &[&str],
        handles: &[(u8, u64)],
    ) -> Vec<RawGroup> {
        // Written twice before R2010: first to find where the handles
        // start, then with that place in the size the frame starts with.
        let write = |endbit: u32| -> (BitWriter, usize) {
            let mut w = BitWriter::new(v);
            w.ot(type_code);
            if v < Version::R2010 {
                w.rl(endbit);
            }
            w.handle(0, handle);
            // No extended data, no reactors, no extension dictionary.
            w.bs(0);
            w.bl(0);
            w.bit(true);
            if v >= Version::R2013 {
                w.bit(false);
            }
            data(&mut w);
            if v >= Version::R2007 {
                if strings.is_empty() {
                    w.bit(false);
                } else {
                    let start = w.len;
                    for s in strings {
                        w.text16(s);
                    }
                    let size = w.len - start;
                    w.rs(size as u16);
                    w.bit(true);
                }
            }
            let endbit = w.len;
            w.handle(4, owner);
            for (code, h) in handles {
                w.handle(*code, *h);
            }
            (w, endbit)
        };
        let (first, endbit) = write(0);
        let (w, endbit) = if v < Version::R2010 {
            write(endbit as u32)
        } else {
            (first, endbit)
        };
        let hex: String = w.data.iter().map(|b| format!("{b:02X}")).collect();
        let mut groups = vec![
            RawGroup::new(102, "{MITCAD_DWG"),
            RawGroup::new(70, type_code.to_string()),
        ];
        if v >= Version::R2010 {
            let handle_bits = w.data.len() * 8 - endbit;
            groups.push(RawGroup::new(90, handle_bits.to_string()));
        }
        groups.push(RawGroup::new(310, hex));
        groups.push(RawGroup::new(102, "}"));
        groups
    }
}
