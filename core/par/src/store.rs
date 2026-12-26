// SPDX-License-Identifier: MIT
//! The object store of a document: the objects of its first cluster
//! stream (`PSMcluster0`), each with its number and its class's name.
//!
//! - `PSMclustertable` names the cluster numbers kept in each cluster
//!   stream; a cluster's space map (`PSMspacemap/0x…`, the number in the
//!   upper bits) gives each object's place, number and form.
//! - `PSMtypetable` names the classes: a form is a class of its own, or a
//!   compact record that names one.
//! - An object runs to the next object's place and begins with a frame that
//!   repeats its form and number: one whose frame does not is not read.

use std::collections::HashMap;
use std::rc::Rc;

use mitcad_cfb::CompoundFile;

use crate::bytes::{count_at, u16_at, u32_at, utf16_at};

/// The first cluster stream and the bytes before its objects.
const CLUSTER: &str = "PSMcluster0";
const FRAME: u16 = 0x5151;

pub struct Store {
    data: Vec<u8>,
    /// The objects by number: their class and bytes.
    objects: HashMap<u32, Object>,
    /// The objects' numbers in the order of their space maps.
    order: Vec<u32>,
    /// The objects the maps name whose frames are not theirs.
    pub unread: usize,
}

struct Object {
    start: usize,
    end: usize,
    /// The class's name, shared by the objects of the class.
    class: Rc<str>,
}

/// The classes: the declared names, and for each compact record the
/// declaration it names (None: its own).
struct Classes {
    names: Vec<Rc<str>>,
    compact: Vec<Option<usize>>,
}

impl Store {
    /// The document's store, or None when it does not read as one.
    pub fn read(file: &CompoundFile) -> Option<Store> {
        /// The first word of a cluster stream.
        const MAGIC: u32 = 0x6C90_F544;
        let classes = classes(&file.read_path("/PSMtypetable").ok()?)?;
        let data = file.read_path(&format!("/{CLUSTER}")).ok()?;
        if u32_at(&data, 0)? != MAGIC {
            return None;
        }
        let clusters = match file.read_path("/PSMclustertable") {
            Ok(table) => clusters(&table)?,
            // (Without a table the stream holds the first cluster.)
            Err(_) => vec![0],
        };
        let mut items = Vec::new();
        for cluster in clusters {
            let name = format!("/PSMspacemap/0x{:08x}", cluster.checked_mul(1 << 13)?);
            items.extend(space_map(&file.read_path(&name).ok()?)?);
        }
        let order: Vec<u32> = items.iter().map(|i| i.number).collect();
        items.sort_by_key(|i| i.offset);
        let mut store = Store {
            objects: HashMap::with_capacity(items.len()),
            order,
            unread: 0,
            data,
        };
        for (i, item) in items.iter().enumerate() {
            let end = items.get(i + 1).map_or(store.data.len(), |n| n.offset);
            let frame = store.data.get(item.offset..end);
            let own = frame.is_some_and(|b| {
                u16_at(b, 0) == Some(FRAME)
                    && u16_at(b, 2) == Some(item.form)
                    && u32_at(b, 4) == Some(item.number)
            });
            match classes.of(item).and_then(|c| classes.names.get(c)) {
                Some(class) if own => {
                    store.objects.insert(
                        item.number,
                        Object {
                            start: item.offset,
                            end,
                            class: class.clone(),
                        },
                    );
                }
                _ => store.unread += 1,
            }
        }
        Some(store)
    }

    /// An object's bytes, from its frame on.
    pub fn object(&self, number: u32) -> Option<&[u8]> {
        let o = self.objects.get(&number)?;
        self.data.get(o.start..o.end)
    }

    /// The name of an object's class, without the prefix some releases
    /// write before it.
    pub fn class(&self, number: u32) -> Option<&str> {
        let name: &str = &self.objects.get(&number)?.class;
        Some(name.strip_prefix("CLSID_").unwrap_or(name))
    }

    /// The numbers of the objects of a class, in the store's order.
    pub fn of_class<'a>(&'a self, class: &'a str) -> impl Iterator<Item = u32> + 'a {
        self.order
            .iter()
            .copied()
            .filter(move |&n| self.class(n) == Some(class))
    }
}

/// One item of a space map.
struct Item {
    offset: usize,
    number: u32,
    form: u16,
    /// The form is a class, not a compact record.
    declared: bool,
}

impl Classes {
    fn of(&self, item: &Item) -> Option<usize> {
        let form = usize::from(item.form);
        if item.declared {
            return Some(form);
        }
        Some(self.compact.get(form).copied().flatten().unwrap_or(form))
    }
}

/// The type table: its two sections, each after a header of twenty bytes
/// that counts its records.
fn classes(b: &[u8]) -> Option<Classes> {
    const SECTION: &[u8] = b"ePyT";
    const HEADER: usize = 20;
    const RECORD: usize = 26;
    let header = |at: usize| -> Option<usize> {
        (b.get(at..at + 4)? == SECTION).then(|| u16_at(b, at + 10).map(usize::from))?
    };
    let declared = header(0)?;
    let mut at = HEADER;
    let mut names = Vec::with_capacity(declared);
    for _ in 0..declared {
        let n = usize::from(u16_at(b, at + 28)?);
        let name = b.get(at + 30..at + 30 + n)?;
        let name = String::from_utf8_lossy(name);
        names.push(Rc::from(name.trim_end_matches('\0')));
        let more = usize::from(u16_at(b, at + 30 + n)?);
        at += 32 + n + more;
    }
    let records = header(at)?;
    at += HEADER;
    let mut compact = Vec::with_capacity(records);
    for _ in 0..records {
        let named = u16_at(b, at + 18)?;
        compact.push((named != 0xFFFF).then_some(usize::from(named)));
        at += RECORD;
    }
    Some(Classes { names, compact })
}

/// The numbers of the clusters the first cluster stream holds.
fn clusters(b: &[u8]) -> Option<Vec<u32>> {
    if b.get(..4)? != b"clst" {
        return None;
    }
    let mut at = 12;
    for _ in 0..u32_at(b, 4)? {
        let name_bytes = count_at(b, at)?;
        let n = count_at(b, at + 7)?;
        let list = b.get(at + 11..(at + 11).checked_add(n.checked_mul(4)?)?)?;
        let name_at = at + 11 + list.len();
        let name = utf16_at(b, name_at, name_bytes / 2)?;
        if name == CLUSTER {
            return Some(
                list.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| u32::from_le_bytes(*c))
                    .collect(),
            );
        }
        at = name_at + name_bytes;
    }
    None
}

/// The items of a space map.
fn space_map(b: &[u8]) -> Option<Vec<Item>> {
    if b.get(..4)? != b"sseg" {
        return None;
    }
    let n = usize::from(u16_at(b, 4)?);
    let free = usize::from(u16_at(b, 10)?);
    let mut at = 12 + 2 * free;
    let mut items = Vec::with_capacity(n);
    for _ in 0..n {
        // The item's length counts what follows it.
        let length = usize::from(u16_at(b, at)?);
        items.push(Item {
            offset: count_at(b, at + 2)?,
            number: u32_at(b, at + 6)?,
            form: u16_at(b, at + 10)? >> 6,
            declared: u16_at(b, at + 16)? & 0x2000 != 0,
        });
        at += 2 + length;
    }
    Some(items)
}
