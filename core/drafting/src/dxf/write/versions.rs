// SPDX-License-Identifier: MIT
//! The DXF versions a drawing is written in (mitcad#5131): R2000
//! (`AC1015`) to R2018 (`AC1032`), named as the sketch DXF export names
//! its versions (`r2000`), and a drawing in a chosen version's form. What
//! the version has no form for is written in the form it has (a true
//! color as the nearest index color, a gradient fill as a solid fill, a
//! multileader as leaders with its text or block reference,
//! [`super::mleader_older`]), or left out (an entity of a later kind, a
//! transparency) and counted in [`LeftOut`], whose notes say it in words.
//!
//! The rest of a version's layout is the writer's: the classes' instance
//! counts from R2004, a dimension's version (280) from R2010, UTF-8 text
//! from R2007 ([`super::write_bytes`]).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::entity::{Color, Entity, EntityKind, Transparency};
use crate::handle::{Handle, HandleSeed};
use crate::region::sat::{Unwritten, unwritten};
use crate::space::Drafting;
use crate::store::Store;

use super::mleader_older::older_form;

/// A DXF version the writer writes, oldest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DxfVersion {
    R2000,
    R2004,
    R2007,
    R2010,
    R2013,
    R2018,
}

impl DxfVersion {
    /// Every version written, oldest first.
    pub const ALL: [DxfVersion; 6] = [
        DxfVersion::R2000,
        DxfVersion::R2004,
        DxfVersion::R2007,
        DxfVersion::R2010,
        DxfVersion::R2013,
        DxfVersion::R2018,
    ];

    /// Its name in commands (`r2000`), as the sketch DXF export's.
    pub fn name(self) -> &'static str {
        match self {
            DxfVersion::R2000 => "r2000",
            DxfVersion::R2004 => "r2004",
            DxfVersion::R2007 => "r2007",
            DxfVersion::R2010 => "r2010",
            DxfVersion::R2013 => "r2013",
            DxfVersion::R2018 => "r2018",
        }
    }

    /// Its `$ACADVER` (`AC1015`).
    pub fn code(self) -> &'static str {
        match self {
            DxfVersion::R2000 => "AC1015",
            DxfVersion::R2004 => "AC1018",
            DxfVersion::R2007 => "AC1021",
            DxfVersion::R2010 => "AC1024",
            DxfVersion::R2013 => "AC1027",
            DxfVersion::R2018 => "AC1032",
        }
    }

    /// Its name for people (`R2000`).
    pub fn label(self) -> &'static str {
        match self {
            DxfVersion::R2000 => "R2000",
            DxfVersion::R2004 => "R2004",
            DxfVersion::R2007 => "R2007",
            DxfVersion::R2010 => "R2010",
            DxfVersion::R2013 => "R2013",
            DxfVersion::R2018 => "R2018",
        }
    }

    /// The version of a name (`r2000`, in any case) or of an `$ACADVER`
    /// (`AC1015`).
    pub fn named(name: &str) -> Option<DxfVersion> {
        let name = name.trim();
        DxfVersion::ALL
            .into_iter()
            .find(|v| v.name().eq_ignore_ascii_case(name) || v.code().eq_ignore_ascii_case(name))
    }

    /// The version of an `$ACADVER`, when it is one the writer writes.
    pub fn of_code(code: &str) -> Option<DxfVersion> {
        let code = code.trim();
        DxfVersion::ALL
            .into_iter()
            .find(|v| v.code().eq_ignore_ascii_case(code))
    }
}

/// What a drawing written in a chosen version lost or had written in
/// another form ([`in_version`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LeftOut {
    /// Entities left out, by DXF type: the version has no such entity.
    pub entities: BTreeMap<String, usize>,
    /// Entities whose transparency was left out (before R2010).
    pub entity_transparencies: usize,
    /// Layers whose transparency was left out (before R2010).
    pub layer_transparencies: usize,
    /// True colors of entities and layers written as the nearest index
    /// color (before R2004).
    pub true_colors: usize,
    /// Gradient fills written as solid fills (before R2004).
    pub gradients: usize,
    /// Regions left out because they have no shape to write: no body and
    /// no loops that make one (mitcad#5218). Every other region is written
    /// in every version, from R2013 its body in the data storage section
    /// (mitcad#5251, mitcad#5369), but for `unread_regions`.
    pub regions: usize,
    /// Regions left out because MitCad could not read their body and the
    /// version keeps a region's body in the other place and form
    /// (mitcad#6171): the entity's text from R2013 on, the data storage
    /// section's binary form before it.
    pub unread_regions: usize,
    /// Multiline texts' background masks left out (before R2004,
    /// mitcad#5222).
    pub masks: usize,
    /// Multiline texts with columns written as a text per column (before
    /// R2007, mitcad#5222).
    pub column_texts: usize,
    /// Multileaders written as leaders with their texts or block
    /// references (before R2007, mitcad#4877).
    pub multileaders_as_leaders: usize,
}

impl LeftOut {
    /// Nothing was left out or written otherwise.
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
            && self.entity_transparencies == 0
            && self.layer_transparencies == 0
            && self.true_colors == 0
            && self.gradients == 0
            && self.regions == 0
            && self.unread_regions == 0
            && self.masks == 0
            && self.column_texts == 0
            && self.multileaders_as_leaders == 0
    }

    /// How many entities were left out.
    pub fn entities_left_out(&self) -> usize {
        self.entities.values().sum()
    }

    /// How many regions were left out, for either reason.
    pub fn regions_left_out(&self) -> usize {
        self.regions + self.unread_regions
    }

    /// Counts a region left out.
    fn count_region(&mut self, why: Unwritten) {
        match why {
            Unwritten::NoShape => self.regions += 1,
            Unwritten::OtherForm => self.unread_regions += 1,
        }
    }

    /// Each kind of loss as a note in words, for a drawing written in
    /// `version` (an `$ACADVER`).
    pub fn notes(&self, version: &str) -> Vec<String> {
        self.notes_in(version, "DXF")
    }

    /// The notes ([`Self::notes`]) of a file of `format` (`DXF`, or `DWG`
    /// for a `.dwg` written in the version's form, mitcad#5249).
    pub fn notes_in(&self, version: &str, format: &str) -> Vec<String> {
        let label = DxfVersion::of_code(version).map_or(version, |v| v.label());
        let mut out = Vec::new();
        for (kind, n) in &self.entities {
            let (one, many) = kind_words(kind);
            out.push(format!(
                "{} left out: a {format} file of {label} has none",
                plural(*n, one, many)
            ));
        }
        if self.multileaders_as_leaders > 0 {
            out.push(format!(
                "{} written as leaders: a DXF file of {label} has none",
                plural(self.multileaders_as_leaders, "multileader", "multileaders")
            ));
        }
        if self.entity_transparencies > 0 {
            out.push(format!(
                "the transparency of {} left out: a {format} file of {label} has none",
                plural(self.entity_transparencies, "entity", "entities")
            ));
        }
        if self.layer_transparencies > 0 {
            out.push(format!(
                "the transparency of {} left out: a {format} file of {label} has none",
                plural(self.layer_transparencies, "layer", "layers")
            ));
        }
        if self.true_colors > 0 {
            out.push(format!(
                "{} written as the nearest index color: a {format} file of {label} has none",
                plural(self.true_colors, "true color", "true colors")
            ));
        }
        if self.gradients > 0 {
            out.push(format!(
                "{} written as a solid fill: a {format} file of {label} has none",
                plural(self.gradients, "gradient fill", "gradient fills")
            ));
        }
        if self.regions > 0 {
            out.push(format!(
                "{} without a shape left out",
                plural(self.regions, "region", "regions")
            ));
        }
        if self.unread_regions > 0 {
            out.push(format!(
                "{} that could not be read left out: a {format} file of {label} keeps a region's shape in another form",
                plural(self.unread_regions, "region", "regions")
            ));
        }
        if self.masks > 0 {
            out.push(format!(
                "the background mask of {} left out: a {format} file of {label} has none",
                plural(self.masks, "multiline text", "multiline texts")
            ));
        }
        if self.column_texts > 0 {
            out.push(format!(
                "{} with columns written as a text per column: a {format} file of {label} has no columns",
                plural(self.column_texts, "multiline text", "multiline texts")
            ));
        }
        out
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// The first `$ACADVER` with entities of a DXF type, for the types that
/// came after R2000; None for the others.
fn first_version_of(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "ACAD_TABLE" | "ARC_DIMENSION" => "AC1018",
        "MULTILEADER" | "HELIX" | "LIGHT" | "SECTIONOBJECT" | "SURFACE" | "PLANESURFACE"
        | "EXTRUDEDSURFACE" | "LOFTEDSURFACE" | "REVOLVEDSURFACE" | "SWEPTSURFACE"
        | "DWFUNDERLAY" | "DGNUNDERLAY" => "AC1021",
        "MESH" | "PDFUNDERLAY" | "NURBSURFACE" => "AC1024",
        "GEOPOSITIONMARKER" => "AC1027",
        _ => return None,
    })
}

/// A DXF type's words in a note.
fn kind_words(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "ACAD_TABLE" => ("table", "tables"),
        "ARC_DIMENSION" => ("arc length dimension", "arc length dimensions"),
        "MULTILEADER" => ("multileader", "multileaders"),
        "HELIX" => ("helix", "helixes"),
        "LIGHT" => ("light", "lights"),
        "SECTIONOBJECT" => ("section plane", "section planes"),
        "MESH" => ("mesh", "meshes"),
        "DWFUNDERLAY" | "DGNUNDERLAY" | "PDFUNDERLAY" => ("underlay", "underlays"),
        "GEOPOSITIONMARKER" => ("position marker", "position markers"),
        _ => ("surface", "surfaces"),
    }
}

/// The index color (1 to 255) nearest a true color; of equally near ones
/// the lowest (red is 1, not 10, which is red too).
pub fn nearest_index(rgb: [u8; 3]) -> u8 {
    let distance = |i: u8| {
        let c = mitcad_dwg::objects::aci_rgb(i);
        (0..3)
            .map(|k| {
                let d = i32::from(c[k]) - i32::from(rgb[k]);
                d * d
            })
            .sum::<i32>()
    };
    // `min_by_key` keeps the last of equal keys: the index breaks ties.
    (1..=255u8).min_by_key(|i| (distance(*i), *i)).unwrap_or(7)
}

/// What a version has: its kinds' first versions are compared with it.
#[derive(Clone, Copy, Debug)]
struct Has<'v> {
    version: &'v str,
    /// True colors and gradients: R2004 (AC1018) on.
    true_color: bool,
    /// Transparency: R2010 (AC1024) on.
    transparency: bool,
}

impl<'v> Has<'v> {
    fn of(version: &'v str) -> Has<'v> {
        Has {
            version,
            true_color: version >= "AC1018",
            transparency: version >= "AC1024",
        }
    }

    fn kind(&self, kind: &str) -> bool {
        first_version_of(kind).is_none_or(|first| self.version >= first)
    }
}

/// An entity in a version's form: None to leave it out, Some(None) as it
/// is, Some(Some(e)) changed.
fn entity_in(e: &Entity, has: Has<'_>, left: &mut LeftOut) -> Option<Option<Entity>> {
    let kind = e.kind.dxf_name();
    if let EntityKind::Region(r) = &e.kind
        && let Some(why) = unwritten(r, has.version)
    {
        left.count_region(why);
        return None;
    }
    if !has.kind(kind) {
        *left.entities.entry(kind.to_string()).or_default() += 1;
        return None;
    }
    let mut changed: Option<Entity> = None;
    if !has.true_color {
        if let EntityKind::Hatch(h) = &e.kind
            && let Some(gradient) = &h.gradient
        {
            let first = gradient.colors.first().copied();
            let e = changed.get_or_insert_with(|| e.clone());
            if let EntityKind::Hatch(h) = &mut e.kind {
                h.gradient = None;
                h.solid = true;
                h.pattern = "SOLID".to_string();
                h.pattern_lines.clear();
            }
            if let Some(color) = first {
                e.common.color = color;
            }
            left.gradients += 1;
        }
        let color = changed.as_ref().map_or(e.common.color, |c| c.common.color);
        if let Color::Rgb(rgb) = color {
            let e = changed.get_or_insert_with(|| e.clone());
            e.common.color = Color::Index(nearest_index(rgb));
            left.true_colors += 1;
        }
    }
    // A multiline text's mask before R2004; its columns before R2007,
    // written as a text per column (mitcad#5222).
    if let EntityKind::MText(m) = &e.kind {
        if !has.true_color && m.mask.is_some() {
            let e = changed.get_or_insert_with(|| e.clone());
            if let EntityKind::MText(m) = &mut e.kind {
                m.mask = None;
            }
            left.masks += 1;
        }
        if has.version < "AC1021" && m.columns.is_some() {
            left.column_texts += 1;
        }
    }
    if !has.transparency && e.common.transparency != Transparency::ByLayer {
        let e = changed.get_or_insert_with(|| e.clone());
        e.common.transparency = Transparency::ByLayer;
        left.entity_transparencies += 1;
    }
    Some(changed)
}

/// What a version's form takes for the entities it makes (a
/// multileader's older form): their handles and the leaders' dimension
/// style.
struct Making {
    seed: HandleSeed,
    dim_style: Handle,
}

/// A space's entities in a version's form; None when none changes.
fn store_in(
    store: &Store<Entity>,
    has: Has<'_>,
    left: &mut LeftOut,
    making: &mut Making,
) -> Option<Store<Entity>> {
    let mut gone = Vec::new();
    let mut changed = Vec::new();
    // Multileaders in the older form, each with the entities made for it.
    let mut older: Vec<(Handle, Vec<Entity>)> = Vec::new();
    for e in store.iter() {
        if let EntityKind::MLeader(m) = &e.kind
            && !has.kind("MULTILEADER")
        {
            let dim_style = making.dim_style;
            let mut next = || making.seed.next_handle();
            let mut made = older_form(e, m, dim_style, &mut next);
            for x in &mut made {
                if let Some(Some(c)) = entity_in(x, has, left) {
                    *x = c;
                }
            }
            left.multileaders_as_leaders += 1;
            gone.push(e.handle);
            older.push((e.handle, made));
            continue;
        }
        match entity_in(e, has, left) {
            None => gone.push(e.handle),
            Some(Some(c)) => changed.push(c),
            Some(None) => {}
        }
    }
    if gone.is_empty() && changed.is_empty() {
        return None;
    }
    let mut out = store.clone();
    // A multileader's older form where it was in the draw order.
    for (old, made) in older {
        let mut anchor = old;
        for x in made {
            let h = x.handle;
            out.push(x);
            out.move_next_to(h, anchor, true);
            anchor = h;
        }
    }
    out.remove_many(&gone);
    for c in changed {
        out.replace(c);
    }
    Some(out)
}

/// A drawing in a version's form (`version` an `$ACADVER`): its entities
/// of kinds the version lacks left out, in its model space, paper spaces
/// and blocks, but before R2007 each multileader as leaders with its text
/// or block reference, under new handles where it was in the draw order
/// (mitcad#4877); before R2004 true colors as the nearest index colors and
/// gradient fills as solid fills; before R2010 no transparency of entities
/// or layers. The drawing as it is when the version has all of it. What
/// a left-out entity held (its constraints, its objects) goes with it as
/// with an erased entity's.
pub fn in_version<'d>(d: &'d Drafting, version: &str) -> (Cow<'d, Drafting>, LeftOut) {
    let has = Has::of(version);
    let mut left = LeftOut::default();
    let mut out: Option<Drafting> = None;
    let mut making = Making {
        seed: d.seed,
        dim_style: d.tables.current_dim_style,
    };
    if let Some(store) = store_in(&d.model, has, &mut left, &mut making) {
        out.get_or_insert_with(|| d.clone()).model = store;
    }
    for (key, store) in &d.papers {
        if let Some(store) = store_in(store, has, &mut left, &mut making) {
            out.get_or_insert_with(|| d.clone())
                .papers
                .insert(key.clone(), store);
        }
    }
    let mut tables = None;
    for block in d.tables.blocks.iter() {
        if let Some(store) = store_in(&block.entities, has, &mut left, &mut making) {
            let t = tables.get_or_insert_with(|| (*d.tables).clone());
            if let Some(b) = t.blocks.get_mut(block.handle) {
                b.entities = store;
            }
        }
    }
    for layer in d.tables.layers.iter() {
        let rgb = match layer.color {
            Color::Rgb(rgb) if !has.true_color => Some(rgb),
            _ => None,
        };
        let alpha = layer.alpha.is_some() && !has.transparency;
        if rgb.is_none() && !alpha {
            continue;
        }
        let t = tables.get_or_insert_with(|| (*d.tables).clone());
        if let Some(l) = t.layers.get_mut(layer.handle) {
            if let Some(rgb) = rgb {
                l.color = Color::Index(nearest_index(rgb));
                left.true_colors += 1;
            }
            if alpha {
                l.alpha = None;
                left.layer_transparencies += 1;
            }
        }
    }
    if let Some(t) = tables {
        out.get_or_insert_with(|| d.clone()).tables = Arc::new(t);
    }
    // The handles the entities made took.
    if making.seed != d.seed {
        out.get_or_insert_with(|| d.clone()).seed = making.seed;
    }
    match out {
        Some(d) => (Cow::Owned(d), left),
        None => (Cow::Borrowed(d), left),
    }
}

/// The regions the writer leaves out of a drawing written in a version (an
/// `$ACADVER`), counted alone (mitcad#6171): for a drawing written in its
/// own version, which [`in_version`] does not form.
pub fn regions_left_out(d: &Drafting, version: &str) -> LeftOut {
    let mut left = LeftOut::default();
    let spaces = std::iter::once(&d.model)
        .chain(d.papers.values())
        .chain(d.tables.blocks.iter().map(|b| &b.entities));
    for e in spaces.flat_map(|s| s.iter()) {
        if let EntityKind::Region(r) = &e.kind
            && let Some(why) = unwritten(r, version)
        {
            left.count_region(why);
        }
    }
    left
}
