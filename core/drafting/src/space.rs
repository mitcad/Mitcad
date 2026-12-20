// SPDX-License-Identifier: MIT
//! A drafting drawing (mitcad#4733): its header, its tables, its model
//! space and the paper spaces of its sheets, each a store of entities, the
//! objects of its file it keeps as they are ([`crate::raw`]) and the seed
//! of its handles. A clone is an undo snapshot: the header and the tables
//! are shared until edited, the stores by chunk.
//!
//! Units (mitcad#4900): the model space and the blocks are in the
//! drawing's unit (its header's [`DrawingUnits`]), as a file has them; a
//! sheet's paper space is in paper millimetres, the sheet's own. Where
//! they meet, the conversion is [`Drafting::mm_per_unit`].

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::constraint::Constraint;
use crate::constraint::standing::StandingCache;
use crate::entity::{Common, Entity, EntityKind};
use crate::handle::{Handle, HandleSeed};
use crate::header::Header;
use crate::raw::RawObject;
use crate::store::Store;
use crate::tables::Tables;
use crate::units::DrawingUnits;

/// Which space: the model space or the paper space of a sheet, by the
/// key the drawing gives the sheet (mitcad#4734).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpaceId {
    Model,
    Paper(String),
}

/// A drafting drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Drafting {
    /// Its header (mitcad#4900): its unit and formats, the line type
    /// scales, the other header variables of its file.
    pub header: Arc<Header>,
    pub tables: Arc<Tables>,
    pub model: Store<Entity>,
    /// The paper spaces by their sheets' keys.
    pub papers: BTreeMap<String, Store<Entity>>,
    /// The objects and table records of the file it was read from that
    /// the drafting does not model (dictionaries, `XRECORD`s, layouts,
    /// applications' objects, `APPID`s, …), by handle in the file's
    /// order: saved and written back as they are. Chunked as a space is,
    /// so that a save writes only what changed.
    pub objects: Store<RawObject>,
    /// DXF's `$HANDSEED`: the next handle given out.
    pub seed: HandleSeed,
    /// The optional constraints of its spaces (mitcad#4753), chunked as a
    /// space is ([`crate::constraint`]).
    pub constraints: Store<Constraint>,
    /// How its constraint groups stand, kept between views and shared by
    /// its copies (mitcad#5132, [`crate::constraint::standing`]); no part
    /// of its content.
    pub(crate) standing: StandingCache,
}

impl Default for Drafting {
    fn default() -> Self {
        Self::new()
    }
}

impl Drafting {
    /// An empty drawing with the tables of a new one.
    pub fn new() -> Drafting {
        Drafting::starting_at(Handle(1))
    }

    /// An empty drawing with the tables of a new one, whose handles start
    /// at `next` (mitcad#4734: after the numbers a drawing's sheets gave
    /// their items before, so that those items keep their numbers as
    /// handles).
    pub fn starting_at(next: Handle) -> Drafting {
        Drafting::new_in(DrawingUnits::default(), next)
    }

    /// An empty drawing in these units (mitcad#4900), its handles from
    /// `next`: its header, and the line types of the unit's measurement
    /// (the ISO set of a metric or unitless drawing, the imperial set of
    /// an imperial one).
    pub fn new_in(units: DrawingUnits, next: Handle) -> Drafting {
        let header = Header::of(units);
        let mut seed = HandleSeed::starting_at(next);
        let tables = Tables::for_measurement(&mut seed, header.measurement);
        let mut d = Drafting::with_tables(tables, seed);
        d.header = Arc::new(header);
        d
    }

    /// An empty drawing with these tables and seed (a reader's start:
    /// [`Tables::empty`] and the file's `$HANDSEED`), its header a new
    /// millimetre drawing's.
    pub fn with_tables(tables: Tables, seed: HandleSeed) -> Drafting {
        Drafting {
            header: Arc::new(Header::default()),
            tables: Arc::new(tables),
            model: Store::new(),
            papers: BTreeMap::new(),
            objects: Store::new(),
            seed,
            constraints: Store::new(),
            standing: StandingCache::default(),
        }
    }

    /// Whether no space and no block holds an entity (the tables may still
    /// differ from a new drawing's).
    pub fn has_no_entities(&self) -> bool {
        self.model.is_empty()
            && self.papers.values().all(Store::is_empty)
            && self.tables.blocks.iter().all(|b| b.entities.is_empty())
    }

    /// A new handle for an entity or a table entry.
    pub fn next_handle(&mut self) -> Handle {
        self.seed.next_handle()
    }

    /// The tables to edit (copied first when a snapshot shares them).
    pub fn tables_mut(&mut self) -> &mut Tables {
        Arc::make_mut(&mut self.tables)
    }

    /// The header to edit (copied first when a snapshot shares it).
    pub fn header_mut(&mut self) -> &mut Header {
        Arc::make_mut(&mut self.header)
    }

    /// The drawing's unit and formats.
    pub fn units(&self) -> &DrawingUnits {
        &self.header.units
    }

    /// Millimetres per unit of a space's coordinates (mitcad#4900): the
    /// model space's (and the blocks') are the drawing's unit, a unitless
    /// drawing's taken as millimetres; a sheet's paper space is in paper
    /// millimetres.
    pub fn mm_per_unit(&self, space: &SpaceId) -> f64 {
        match space {
            SpaceId::Model => self.header.units.mm_per_unit().unwrap_or(1.0),
            SpaceId::Paper(_) => 1.0,
        }
    }

    /// The properties a new entity drawn by a command takes: the current
    /// layer, the current line type `$CELTYPE` (mitcad#5228; by layer
    /// when the drawing has none of its name), the rest by layer, its line
    /// type scale `$CELTSCALE`, its plot style the current one (mitcad#5225,
    /// `$CEPSNTYPE`), its color `$CECOLOR`, line weight `$CELWEIGHT` and
    /// transparency `CETRANSPARENCY` (mitcad#5543; by layer where the
    /// drawing has none).
    pub fn new_common(&self) -> Common {
        let mut common = Common::on(self.tables.current_layer);
        common.linetype_scale = self.header.celtscale;
        common.color = crate::variables::current_color(self);
        common.lineweight = crate::variables::current_lineweight(self);
        common.transparency = self.header.cetransparency;
        common.plot_style = crate::plot::names::current_style(&self.header);
        let current = crate::variables::current_linetype(self);
        if current.eq_ignore_ascii_case("byblock") {
            common.linetype = crate::entity::LinetypeRef::ByBlock;
        } else if !current.eq_ignore_ascii_case("bylayer")
            && let Some(handle) = self.tables.linetype_named(&current)
        {
            common.linetype = crate::entity::LinetypeRef::Handle(handle);
        }
        common
    }

    pub fn space(&self, id: &SpaceId) -> Option<&Store<Entity>> {
        match id {
            SpaceId::Model => Some(&self.model),
            SpaceId::Paper(key) => self.papers.get(key),
        }
    }

    pub fn space_mut(&mut self, id: &SpaceId) -> Option<&mut Store<Entity>> {
        match id {
            SpaceId::Model => Some(&mut self.model),
            SpaceId::Paper(key) => self.papers.get_mut(key),
        }
    }

    /// Adds an entity on top of a space's draw order with a new handle
    /// (a block reference with its extent worked out, an object of an
    /// annotative style annotative at the current annotation scale,
    /// mitcad#4901); None when there is no such space.
    pub fn add(&mut self, id: &SpaceId, common: Common, kind: EntityKind) -> Option<Handle> {
        self.space(id)?;
        let handle = self.seed.next_handle();
        let mut entity = Entity::new(handle, common, kind);
        self.annotate_new(&mut entity);
        self.place(&mut entity);
        self.space_mut(id)?.push(entity);
        Some(handle)
    }

    /// Works out what an entity keeps of the tables: a block reference's
    /// extent and, clipped, what it shows (mitcad#5314), a tolerance's
    /// extent, what a text's box takes from its style (mitcad#5015).
    pub fn place(&self, entity: &mut Entity) {
        entity.clip_area = None;
        match &mut entity.kind {
            EntityKind::Insert(insert) => {
                let area = self
                    .tables
                    .clip_area(insert, entity.common.xclip.as_deref());
                insert.extent = match &area {
                    Some(area) => area.extent(insert),
                    None => self.tables.insert_extent(insert),
                };
                entity.clip_area = area.map(Box::new);
            }
            EntityKind::Tolerance(t) => t.extent = self.tables.tolerance_extent(t),
            _ => {}
        }
        entity.text_face = self.tables.text_face(&entity.kind);
    }

    /// Every handle in use: the tables', the blocks' entities', the
    /// spaces' entities' (and what those own) and the raw objects'.
    pub fn handles(&self) -> Vec<Handle> {
        let mut out = self.tables.handles();
        for space in std::iter::once(&self.model).chain(self.papers.values()) {
            out.extend(space.handles());
            for e in space.iter() {
                e.push_owned_handles(&mut out);
            }
        }
        out.extend(self.objects.handles());
        out.extend(self.constraints.handles());
        out
    }

    /// Makes the seed give out none of the handles in use (after a
    /// reading).
    pub fn reserve_handles(&mut self) {
        for h in self.handles() {
            self.seed.reserve(h);
        }
    }

    /// How many entities the drawing has, in its spaces and blocks.
    pub fn entity_count(&self) -> usize {
        self.model.len()
            + self.papers.values().map(Store::len).sum::<usize>()
            + self
                .tables
                .blocks
                .iter()
                .map(|b| b.entities.len())
                .sum::<usize>()
    }
}
