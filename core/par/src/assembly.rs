// SPDX-License-Identifier: MIT
//! An assembly's references: the files it links, and each occurrence of
//! them with its placement.
//!
//! - The object of class `References Collection Object` lists the
//!   references in their order, each with its number and maybe a name.
//! - A reference's object (`JAsmReference`) has the number of the site its
//!   file is linked by, its placement and the box of the file's bodies.
//! - The site's storage keeps the link: the file's path as it was saved,
//!   and the path from the assembly's folder.
//! - The stream `IOT/Default` says which references are hidden; the stream
//!   `Preview/Structure/IOT` which take part: one that it leaves out is
//!   suppressed. A file without the second says nothing of it.

use std::collections::{HashMap, HashSet};

use mitcad_cfb::EntryKind;

use crate::bytes::{count_at, f64_at, f64s_at, u16_at, u32_at, utf16_at};
use crate::document::Document;
use crate::store::Store;

/// A linked file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linked {
    /// Its path when the assembly was saved.
    pub path: String,
    /// The path from the assembly's folder: how many folders up from the
    /// assembly's own file (1: its folder), and the way down.
    pub relative: Option<(u16, String)>,
}

impl Linked {
    /// The assembly's own path when it was saved, as far as this link
    /// tells: the folder the link's way down begins in, with folders
    /// without a name for those it goes up through. None when it does not.
    pub fn assembly_path(&self) -> Option<String> {
        let (up, down) = self.relative.as_ref()?;
        let up = usize::from(*up).checked_sub(1).filter(|&n| n <= 32)?;
        let down = down.trim_start_matches(['\\', '/']);
        let at = self.path.len().checked_sub(down.len())?;
        let same = !down.is_empty()
            && self.path.is_char_boundary(at)
            && self.path[at..].eq_ignore_ascii_case(down)
            && self.path[..at].ends_with(['\\', '/']);
        same.then(|| format!("{}{}?", &self.path[..at], "?\\".repeat(up)))
    }
}

/// An occurrence of a linked file.
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    /// The name the assembly gives it.
    pub name: Option<String>,
    /// Its file's place in [`Assembly::files`]; None where the assembly
    /// names none.
    pub file: Option<usize>,
    /// Its placement in the assembly (metres), rows of `[m0, m1, m2, t]`
    /// (`p' = M p + t`).
    pub rows: [[f64; 4]; 3],
    pub hidden: bool,
    pub suppressed: bool,
    /// The box of its file's bodies in their own coordinates (metres).
    pub bounds: Option<([f64; 3], [f64; 3])>,
}

/// What an assembly's file holds.
#[derive(Clone, Debug, Default)]
pub struct Assembly {
    pub files: Vec<Linked>,
    pub references: Vec<Reference>,
    /// References the list names that were not read.
    pub unread: usize,
    /// How many relationships hold the components in their places.
    pub relationships: usize,
    /// The assembly cuts or joins its components in features of its own.
    pub own_features: bool,
    /// What was not read, in words.
    pub notes: Vec<String>,
}

/// Reads an assembly, or says in words why not.
pub fn read_assembly(document: &Document) -> Result<Assembly, String> {
    let file = &document.file;
    let damaged = || document.because("the list of the assembly's components cannot be read");
    let store = Store::read(file).ok_or_else(damaged)?;
    let collection = store
        .of_class("References Collection Object")
        .next()
        .and_then(|n| store.object(n));
    // (An assembly without a component keeps no list.)
    let listed = match collection {
        Some(object) => references(object).ok_or_else(damaged)?,
        None if store.of_class("JAsmReference").next().is_none() => Vec::new(),
        None => return Err(damaged()),
    };
    let mut assembly = Assembly {
        relationships: store
            .of_class("Constraints Collection Object")
            .next()
            .and_then(|n| u32_at(store.object(n)?, 16))
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0),
        own_features: file.entries().any(|(path, entry)| {
            // The document of the assembly's own features lies in a site.
            entry.kind == EntryKind::Stream
                && path.matches('/').count() == 3
                && entry.name.to_ascii_uppercase().starts_with("STREAM")
        }),
        ..Assembly::default()
    };
    let hidden = match file.read_path("/IOT/Default") {
        Err(_) => HashSet::new(),
        Ok(b) => hidden_references(&b).unwrap_or_else(|| {
            assembly.notes.push(
                "which components are hidden could not be read: all of them are shown".to_owned(),
            );
            HashSet::new()
        }),
    };
    let taking_part = match file.read_path("/Preview/Structure/IOT") {
        Err(_) => None,
        Ok(b) => {
            let list = active_references(&b);
            if list.is_none() {
                assembly.notes.push(
                    "which components are suppressed could not be read: all of them came in"
                        .to_owned(),
                );
            }
            list
        }
    };
    let mut sites: HashMap<u32, Option<usize>> = HashMap::new();
    for (number, name) in listed {
        let read = store
            .object(number)
            .filter(|_| store.class(number) == Some("JAsmReference"))
            .and_then(|object| placement(object, &store));
        let Some((site, rows, bounds)) = read else {
            assembly.unread += 1;
            continue;
        };
        let index = *sites.entry(site).or_insert_with(|| {
            let linked = file
                .read_path(&format!("/JSite{site}/\u{1}Ole"))
                .ok()
                .and_then(|b| link(&b))?;
            // Two sites of one file are one file.
            let known = assembly
                .files
                .iter()
                .position(|f| f.path.eq_ignore_ascii_case(&linked.path));
            Some(known.unwrap_or_else(|| {
                assembly.files.push(linked);
                assembly.files.len() - 1
            }))
        });
        assembly.references.push(Reference {
            name,
            file: index,
            rows,
            hidden: hidden.contains(&number),
            suppressed: taking_part.as_ref().is_some_and(|t| !t.contains(&number)),
            bounds,
        });
    }
    if assembly.unread > 0 && assembly.references.is_empty() {
        return Err(damaged());
    }
    Ok(assembly)
}

/// The references the collection lists: their numbers and names.
fn references(b: &[u8]) -> Option<Vec<(u32, Option<String>)>> {
    let form = *b.get(15)?;
    let n = count_at(b, 16)?;
    if n > b.len() {
        return None;
    }
    let text = |raw: &[u8]| -> Option<String> {
        let raw = raw.strip_suffix(&[0]).unwrap_or(raw);
        (raw.is_ascii() && !raw.is_empty()).then(|| String::from_utf8_lossy(raw).into_owned())
    };
    let mut out = Vec::with_capacity(n);
    if form == 1 {
        let mut at = 20;
        for _ in 0..n {
            let length = count_at(b, at)?;
            let end = (at + 4).checked_add(length)?;
            let name = text(b.get(at + 4..end)?);
            out.push((u32_at(b, end)?, name));
            at = end + 4;
        }
    } else {
        // A bit for each entry: set where no name follows its number.
        let bits = b.get(20..20 + n.div_ceil(8))?;
        let mut at = 20 + bits.len();
        for i in 0..n {
            let number = u32_at(b, at)?;
            at += 4;
            let mut name = None;
            if (bits[i / 8] >> (i % 8)) & 1 == 0 {
                // (The byte is four times the name's length.)
                let length = usize::from(*b.get(at)?);
                if length % 4 != 0 {
                    return None;
                }
                name = text(b.get(at + 1..at + 1 + length / 4)?);
                at += 1 + length / 4;
            }
            out.push((number, name));
        }
    }
    let mut seen = HashSet::new();
    out.retain(|(number, _)| seen.insert(*number));
    Some(out)
}

/// A reference's site, placement and its file's box.
type Placement = (u32, [[f64; 4]; 3], Option<([f64; 3], [f64; 3])>);

/// How far the one that closes a placement may be from 1: the file's own
/// sums round it (0.9999999999999997). As the model takes a transform's
/// last row (`mitcad_model::assembly`).
const ONE_TOLERANCE: f64 = 1e-9;

fn placement(b: &[u8], store: &Store) -> Option<Placement> {
    // The site's number, then nine doubles of rotation, three of
    // translation and a one; an older release writes them earlier.
    let at = |start: usize| -> Option<(u32, [[f64; 4]; 3])> {
        let site = u32_at(b, start)?;
        if store.class(site) != Some("JSite") {
            return None;
        }
        // Its row i is where the file's axis i points.
        let r: [f64; 9] = f64s_at(b, start + 12)?;
        let t: [f64; 3] = f64s_at(b, start + 84)?;
        let closed = (f64_at(b, start + 108)? - 1.0).abs() <= ONE_TOLERANCE;
        closed.then(|| {
            (
                site,
                std::array::from_fn(|i| [r[i], r[3 + i], r[6 + i], t[i]]),
            )
        })
    };
    let (site, rows, bounds) = match at(113) {
        Some((site, rows)) => (site, rows, f64s_at::<6>(b, 46)),
        None => {
            let (site, rows) = at(101)?;
            (site, rows, None)
        }
    };
    let bounds = bounds
        .map(|v| ([v[0], v[1], v[2]], [v[3], v[4], v[5]]))
        .filter(|(lo, hi)| (0..3).all(|k| lo[k] <= hi[k]) && lo != hi);
    Some((site, rows, bounds))
}

/// A site's link: two file monikers, the file's path as it was saved and
/// the path from the assembly's folder.
fn link(b: &[u8]) -> Option<Linked> {
    let (_, path, end) = moniker(b, 12)?;
    // (A number stands between the two.)
    let relative = moniker(b, end + 4).map(|(up, path, _)| (up, path));
    Some(Linked { path, relative })
}

/// A file moniker (MS-SHLLINK, MS-OLEDS): its folders up, its path and
/// where it ends.
fn moniker(b: &[u8], at: usize) -> Option<(u16, String, usize)> {
    const FILE_MONIKER: [u8; 16] = [0x03, 0x03, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    if b.get(at..at + 16)? != FILE_MONIKER {
        return None;
    }
    let up = u16_at(b, at + 16)?;
    let length = count_at(b, at + 18)?;
    let short_end = (at + 22).checked_add(length)?;
    let short = b.get(at + 22..short_end)?;
    // (The server's part of a network path, or 0xFFFF.)
    if u16_at(b, short_end + 2)? != 0xDEAD {
        return None;
    }
    let more = short_end + 24;
    let size = count_at(b, more)?;
    if size == 0 {
        // Plain letters only: other bytes would be of an unknown code page.
        let short = short.strip_suffix(&[0]).unwrap_or(short);
        let path = std::str::from_utf8(short).ok().filter(|s| s.is_ascii())?;
        return (!path.is_empty()).then(|| (up, path.to_owned(), more + 4));
    }
    let bytes = count_at(b, more + 4)?;
    let path = utf16_at(b, more + 10, bytes / 2)?;
    let end = (more + 4).checked_add(size)?;
    (!path.is_empty() && end <= b.len()).then_some((up, path, end))
}

/// How deep the lists of occurrences nest.
const MAX_DEPTH: usize = 64;

/// The references the display list hides. None when it does not read.
fn hidden_references(b: &[u8]) -> Option<HashSet<u32>> {
    const NODE: u32 = 0x8000_0000;
    const HIDDEN: u32 = 0x2;
    /// Skips the records of a node from its count on, each given to `take`
    /// (its flags and its number).
    fn members(
        b: &[u8],
        mut at: usize,
        plain: bool,
        depth: usize,
        take: &mut dyn FnMut(u32, u32),
    ) -> Option<usize> {
        if depth > MAX_DEPTH {
            return None;
        }
        let count = u32_at(b, at)?;
        at += 4;
        for _ in 0..count {
            let flags = u32_at(b, at)?;
            // (The older form has no word between flags and number.)
            let (detail, number, mut next) = if plain {
                (0, u32_at(b, at + 4)?, at + 8)
            } else {
                (u32_at(b, at + 4)?, u32_at(b, at + 8)?, at + 12)
            };
            take(flags, number);
            if flags & NODE != 0 {
                if !plain {
                    next = next.checked_add(4 + count_at(b, next)?.checked_mul(12)?)?;
                }
                next = members(b, next, plain, depth + 1, &mut |_, _| {})?;
            } else {
                next += 4 * usize::from(flags & 0x1 != 0) + 4 * usize::from(flags & 0x8_0000 != 0);
                if flags & 0x8000 != 0 {
                    next += 140;
                }
                if detail & 0x1_0000 != 0 {
                    next = next.checked_add(4 + count_at(b, next)?.checked_mul(8)?)?;
                }
            }
            at = next;
        }
        Some(at)
    }
    // The form, then the root: a node like the others.
    let plain = u32_at(b, 0)? == 1;
    if u32_at(b, 4)? & NODE == 0 {
        return None;
    }
    let mut root: usize = if plain { 12 } else { 16 };
    if !plain {
        root = (root + 4).checked_add(count_at(b, root)?.checked_mul(12)?)?;
    }
    let mut hidden = HashSet::new();
    let end = members(b, root, plain, 0, &mut |flags, number| {
        if flags & HIDDEN != 0 {
            hidden.insert(number);
        }
    })?;
    (end <= b.len()).then_some(hidden)
}

/// The references that take part in the assembly. None when the list does
/// not read to its end.
fn active_references(b: &[u8]) -> Option<HashSet<u32>> {
    const NODE: u32 = 0x8000_0000;
    fn item(b: &[u8], at: usize, depth: usize) -> Option<(u32, usize)> {
        if depth > MAX_DEPTH {
            return None;
        }
        let flags = u32_at(b, at)?;
        let detail = u32_at(b, at + 4)?;
        let number = u32_at(b, at + 8)?;
        let mut next = at + 12;
        let node = flags & NODE != 0;
        if !node && detail & 0x40_0000 != 0 {
            next += 8;
        }
        if detail & 0x1_0000 != 0 {
            next = next.checked_add(4 + count_at(b, next)?.checked_mul(8)?)?;
        }
        if node {
            let members = u32_at(b, next)?;
            next += 4;
            for _ in 0..members {
                next = item(b, next, depth + 1)?.1;
            }
        }
        Some((number, next))
    }
    let mut at = 20;
    let mut active = HashSet::new();
    for _ in 0..u32_at(b, 16)? {
        let (number, next) = item(b, at, 0)?;
        active.insert(number);
        at = next;
    }
    (at == b.len()).then_some(active)
}
