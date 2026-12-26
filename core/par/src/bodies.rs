// SPDX-License-Identifier: MIT
//! A component's bodies: the kernel streams that hold its present state,
//! read by `mitcad_xt`, each body with its name, colours and whether it is
//! shown.
//!
//! The streams lie in one storage of the root and say by their names what
//! they hold:
//!
//! - `STREAM<n>.P_B`, a partition, or `STREAM<n>.X_B`, a transmit of
//!   bodies: the component's bodies as they were last saved. Where both
//!   are there, the partition.
//! - `STREAM<n>.D_B`: the changes between the partition's marks. They lead
//!   back from it (what Undo goes through); where they do not, the
//!   partition is not the last state, and is not brought in as if it were.
//! - `CNSTRCT<n>.P_B`: construction bodies.
//! - `STREAM<n>FLAT<m>.P_B`, `STREAM<n>S<m>.P_B`: the flat pattern of a
//!   folded sheet, a simplified copy: other states of the same bodies, not
//!   bodies of their own.
//!
//! The kernel's format gives a body its attributes: its number and role
//! (`…/BODY_ID_ATTRIB`), its style (`…/Styles`). The document's list of
//! bodies (`PartsLiteData`) has their names by that number.

use std::collections::BTreeMap;

use mitcad_cfb::{CompoundFile, EntryKind};
use mitcad_xt::convert::{Attribute, attributes};
use mitcad_xt::read::{deltas_lead_back, file_header};
use mitcad_xt::{BodyKind, Options, XtBody, XtFile};

use crate::bytes::{count_at, u32_at, utf16_at};
use crate::document::Document;
use crate::styles::Styles;

/// A body of a component.
#[derive(Clone, Debug)]
pub struct StoredBody {
    /// Its geometry, with the colours of the document's styles.
    pub body: XtBody,
    /// Its name in the document.
    pub name: Option<String>,
    /// Whether the document shows it (true when it does not say).
    pub shown: bool,
    /// A construction body, not one of the component's own.
    pub construction: bool,
}

/// What a component's file holds.
#[derive(Clone, Debug, Default)]
pub struct Component {
    pub bodies: Vec<StoredBody>,
    /// The modeler version that wrote the bodies.
    pub modeller_version: Option<u32>,
    pub material: Option<String>,
    /// The file also keeps the flat pattern of its folded sheet.
    pub flat_pattern: bool,
    /// What of the file's bodies was not read, in words.
    pub notes: Vec<String>,
}

/// What a kernel stream holds, by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StreamKind {
    Partition(u32),
    Transmit(u32),
    Changes(u32),
    Construction(u32),
    FlatPattern,
}

/// The kind of a kernel stream; None for the others (sketches, regions,
/// simplified copies).
fn stream_kind(name: &str) -> Option<StreamKind> {
    let name = name.to_ascii_uppercase();
    let (stem, ending) = name.rsplit_once('.')?;
    let number = |text: &str| -> Option<u32> {
        (text.bytes().all(|c| c.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    };
    if let Some(rest) = stem.strip_prefix("CNSTRCT") {
        return (ending == "P_B").then(|| number(rest).map(StreamKind::Construction))?;
    }
    let rest = stem.strip_prefix("STREAM")?;
    if let Some((n, flat)) = rest.split_once("FLAT") {
        return (ending == "P_B" && number(n).is_some() && number(flat).is_some())
            .then_some(StreamKind::FlatPattern);
    }
    let n = number(rest)?;
    match ending {
        "P_B" => Some(StreamKind::Partition(n)),
        "X_B" => Some(StreamKind::Transmit(n)),
        "D_B" => Some(StreamKind::Changes(n)),
        _ => None,
    }
}

/// The roles a body's number gives it that make it another state of a body
/// already there: the flat pattern, a simplified copy.
const FLAT_ROLE: u32 = 87;
const SIMPLIFIED_ROLE: u32 = 93;
const CONSTRUCTION_ROLE: u32 = 96;

/// Reads a component's bodies, or says in words why there are none to
/// bring in.
pub fn read_component(document: &Document) -> Result<Component, String> {
    let file = &document.file;
    let mut partitions = BTreeMap::new();
    let mut transmits = BTreeMap::new();
    let mut changes = BTreeMap::new();
    let mut constructions = BTreeMap::new();
    let mut component = Component {
        material: document.material(),
        ..Component::default()
    };
    for (path, entry) in file.entries() {
        // A storage of the root, then the stream: deeper ones belong to
        // documents kept inside this one.
        if entry.kind != EntryKind::Stream || path.matches('/').count() != 2 {
            continue;
        }
        match stream_kind(&entry.name) {
            Some(StreamKind::Partition(n)) => _ = partitions.insert(n, path),
            Some(StreamKind::Transmit(n)) => _ = transmits.insert(n, path),
            Some(StreamKind::Changes(n)) => _ = changes.insert(n, path),
            Some(StreamKind::Construction(n)) => _ = constructions.insert(n, path),
            Some(StreamKind::FlatPattern) => component.flat_pattern = true,
            None => {}
        }
    }
    let styles = Styles::read(file);
    let listed = listed_bodies(file);
    let mut failed = Vec::new();
    // The bodies' streams: of each number the partition, else the transmit.
    let mut streams: BTreeMap<u32, (&str, Option<&str>)> =
        transmits.into_iter().map(|(n, p)| (n, (p, None))).collect();
    for (n, path) in partitions {
        streams.insert(n, (path, changes.get(&n).copied()));
    }
    // Changes made after a partition refuse the whole file: the rest of its
    // bodies (a helper surface) must not pass for all of them.
    for changes in streams.values().filter_map(|(_, changes)| *changes) {
        let note = check_changes(file, changes).map_err(|why| document.because(&why))?;
        component.notes.extend(note);
    }
    for (path, _) in streams.into_values() {
        if let Err(why) = read_stream(file, path, false, &styles, &listed, &mut component) {
            failed.push(why);
        }
    }
    for path in constructions.into_values() {
        if let Err(why) = read_stream(file, path, true, &styles, &listed, &mut component) {
            failed.push(why);
        }
    }
    if component.bodies.is_empty() && !failed.is_empty() {
        failed.dedup();
        return Err(document.because(&failed.join("; ")));
    }
    for why in failed {
        component
            .notes
            .push(document.because(&format!("some of its bodies were not read: {why}")));
    }
    Ok(component)
}

/// Checks that the partition beside the stream of changes `path` is the last
/// state of its bodies: the reason to refuse the file where it is not, a
/// note where the changes do not say.
fn check_changes(file: &CompoundFile, path: &str) -> Result<Option<String>, String> {
    match file.read_path(path).ok().map(|b| deltas_lead_back(&b)) {
        Some(Ok(true)) => Ok(None),
        Some(Ok(false)) => Err("the file keeps the last changes to its bodies apart from them, which this import does not read: open the file in the program that made it, save it again and import it".to_owned()),
        Some(Err(_)) | None => Ok(Some(
            "whether changes were made after the bodies were stored could not be read: check that they are as last saved"
                .to_owned(),
        )),
    }
}

/// Reads a stream's bodies into the component.
fn read_stream(
    file: &CompoundFile,
    path: &str,
    construction_stream: bool,
    styles: &Styles,
    listed: &BTreeMap<u32, Listed>,
    component: &mut Component,
) -> Result<(), String> {
    const DAMAGED: &str = "the stored bodies are damaged or cut short";
    let data = file.read_path(path).map_err(|_| DAMAGED.to_owned())?;
    let version = file_header(&data).ok().and_then(|h| h.version);
    let xt = XtFile::read(&data).map_err(|_| match version {
        Some(v) if !mitcad_xt::schema::version_checked(v) => format!(
            "the bodies are of modeler version {}, which this import does not read",
            mitcad_xt::schema::major_version(v)
        ),
        _ => DAMAGED.to_owned(),
    })?;
    component.modeller_version = component.modeller_version.or(version);
    for mut body in mitcad_xt::bodies(&xt, &Options::default()) {
        let of = |node: u32| xt.node(node).map(attributes).unwrap_or_default();
        let own = of(body.node);
        let identity = identity(&own);
        if matches!(identity.role, Some(FLAT_ROLE | SIMPLIFIED_ROLE)) {
            component.flat_pattern |= identity.role == Some(FLAT_ROLE);
            continue;
        }
        let entry = identity.number.and_then(|n| listed.get(&n));
        let construction = construction_stream
            || identity.role == Some(CONSTRUCTION_ROLE)
            || (identity.role.is_none() && entry.is_some_and(|e| e.construction));
        let name = entry.and_then(|e| e.name.clone());
        if body.kind == BodyKind::Wire || body.body.faces.is_empty() {
            component.notes.push(match &name {
                Some(name) => format!("{name}: only curves, not brought in"),
                None => "a body of curves only was not brought in".to_owned(),
            });
            continue;
        }
        let style = style_key(&own)
            .and_then(|key| styles.style(key))
            .or_else(|| styles.default_style(construction));
        let mut see_through = false;
        if let Some(style) = style {
            body.colour = Some(style.colour);
            see_through |= style.transparency > 0.0;
        }
        for (face, node) in body.face_nodes.iter().enumerate() {
            if let Some(style) = style_key(&of(*node)).and_then(|key| styles.style(key))
                && let Some(colour) = body.face_colours.get_mut(face)
            {
                *colour = Some(style.colour);
                see_through |= style.transparency > 0.0;
            }
        }
        if see_through {
            component.notes.push(match &name {
                Some(name) => format!("{name}: see-through in the file, came in opaque"),
                None => "a body is see-through in the file: it came in opaque".to_owned(),
            });
        }
        component.bodies.push(StoredBody {
            body,
            name,
            shown: entry.is_none_or(|e| e.shown),
            construction,
        });
    }
    Ok(())
}

/// What a body's own attributes say of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Identity {
    /// Its number in the document's list of bodies.
    number: Option<u32>,
    role: Option<u32>,
}

fn identity(attributes: &[Attribute]) -> Identity {
    let Some(a) = named(attributes, "/BODY_ID_ATTRIB") else {
        return Identity::default();
    };
    let number = a
        .reals
        .first()
        .copied()
        .filter(|n| n.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(n));
    // The text ends with the role: `… Type86`.
    let role = a
        .text
        .trim_end_matches('\0')
        .rsplit_once("Type")
        .and_then(|(_, role)| role.trim().parse().ok());
    Identity {
        number: number.map(|n| n as u32),
        role,
    }
}

/// The key of the style a body or a face names.
fn style_key(attributes: &[Attribute]) -> Option<u32> {
    let key = *named(attributes, "/Styles")?.ints.get(1)?;
    // (Kept as a signed number.)
    let key = i32::try_from(key).ok()?.cast_unsigned();
    (key != 0).then_some(key)
}

/// The attribute whose name, after its maker's, is `name`.
fn named<'a>(attributes: &'a [Attribute], name: &str) -> Option<&'a Attribute> {
    attributes.iter().find(|a| a.name.ends_with(name))
}

/// A body in the document's list.
#[derive(Clone, Debug, PartialEq)]
struct Listed {
    name: Option<String>,
    shown: bool,
    construction: bool,
}

/// The document's list of bodies, by their numbers.
fn listed_bodies(file: &CompoundFile) -> BTreeMap<u32, Listed> {
    const MARK: &[u8] = b"QQQQ";
    let mut out = BTreeMap::new();
    let Ok(b) = file.read_path("/PartsLiteData") else {
        return out;
    };
    let mut at = 0;
    while let Some(next) = b[at..].windows(MARK.len()).position(|w| w == MARK) {
        at += next;
        if let Some((number, listed)) = listed_body(&b[at..]) {
            out.entry(number).or_insert(listed);
        }
        at += MARK.len();
    }
    out
}

/// The body an entry of the list is of; None for the entries of other
/// things.
fn listed_body(b: &[u8]) -> Option<(u32, Listed)> {
    /// The body is displayed.
    const SHOWN: u32 = 0x0800;
    let shown = u32_at(b, 8)? & SHOWN != 0;
    // The name of the feature that made the body comes before the body's.
    let feature_name = |at: usize| -> Option<usize> {
        let units = count_at(b, at)?;
        let name = b.get(at + 4..(at + 4).checked_add(units.checked_mul(2)?)?)?;
        name.ends_with(&[0, 0]).then_some(at + 4 + name.len())
    };
    match u32_at(b, 4)? {
        8 => {
            let construction = match u32_at(b, 16)? {
                1 | 15 => false,
                2 => true,
                _ => return None,
            };
            let end = feature_name(28)?;
            let units = count_at(b, end + 76)?;
            let name = (units <= 1024)
                .then(|| utf16_at(b, end + 80, units))
                .flatten()
                .filter(|n| !n.trim().is_empty());
            Some((
                u32_at(b, 20)?,
                Listed {
                    name,
                    shown,
                    construction,
                },
            ))
        }
        // An older release's entry, which keeps no name of the body.
        4 => {
            let construction = match u32_at(b, 12)? {
                1 => false,
                2 => true,
                _ => return None,
            };
            feature_name(20)?;
            Some((
                u32_at(b, 16)?,
                Listed {
                    name: None,
                    shown,
                    construction,
                },
            ))
        }
        _ => None,
    }
}
