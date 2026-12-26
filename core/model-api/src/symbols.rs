// SPDX-License-Identifier: MIT
//! The Symbol Library as JSON (mitcad#6225; `reference/drafting.md` "The
//! Symbol Library"): the commands `symbol.add` (Export as Symbol),
//! `symbol.place`, `symbol.update` (Update from Library), `symbol.edit`,
//! `symbol.delete`, `symbol.copy`, `symbol.import` and `symbol.export`,
//! and the queries `symbols` (list and search), `symbol_picture`,
//! `symbol_selection`, `symbol_origin` and `symbol_import`.
//!
//! A symbol is named `library:name` or `library:id` (`design`, `my`,
//! `mitcad`), or by its name alone, looked up in This Design, My Library
//! and MitCad in that order. The drawings' side is
//! `mitcad_drafting::symbols`, the sketches' `mitcad_model`'s
//! `document/symbols.rs`, My Library's files `symbol_library.rs`; here the
//! three meet. What changes This Design, a sketch or a drawing is one undo
//! step; My Library is the person's own and no design's undo.

use mitcad_model_commands::prelude::*;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::drawings::DrawingsOps as _;
use mitcad_model::drafting::symbols::search::{Shown, ranked};
use mitcad_model::drafting::symbols::{
    self, PlaceSpec, SketchForm, Symbol, SymbolLabel, SymbolLibrary, SymbolMark, SymbolPlaces,
    SymbolSize, SymbolSource, SymbolView, library_text, read_library, standard,
};
use mitcad_model::drafting::transform::Similarity;
use mitcad_model::drafting::{Drafting, EntityKind, Handle, Rect, SpaceId, clipboard, modify};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::sketch::ConstraintUid;
use mitcad_model::sketch::modify::Item;
use mitcad_model::symbol_library;
use mitcad_model::thread_library::{new_id, valid_id};
use mitcad_model::{Document, ModelError};
use mitcad_model_drawing::def::Drawing;

/// What becomes of a symbol whose name the library has already.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Clash {
    /// Nothing is done; refused in words.
    #[default]
    Refuse,
    /// The library's symbol takes the new drawing, its id kept.
    Replace,
    /// The new one gets a free name.
    KeepBoth,
    /// The new one is left out.
    Skip,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum SymbolCommand {
        "symbol.add" => Add {
            /// The library it is saved in: `design` (the default) or `my`.
            #[serde(default)]
            library: Option<String>,
            name: String,
            /// Left out, a replaced symbol keeps its group, and so its
            /// words and size; a new one has none and is True Size.
            #[serde(default)]
            group: Option<String>,
            #[serde(default)]
            words: Option<String>,
            /// `true` or `paper`.
            #[serde(default)]
            size: Option<SymbolSize>,
            /// The base point in the selection's coordinates; its middle
            /// when left out.
            #[serde(default)]
            base: Option<[f64; 2]>,
            /// Replaces the library's symbol of that name; refused else.
            #[serde(default)]
            replace: bool,
            /// A sketch's selection: the sketch and its items (`p3`, `c4`,
            /// `t5`).
            #[serde(default)]
            sketch: Option<FeatureUid>,
            #[serde(default)]
            items: Vec<String>,
            /// Or a drawing's: its entities' handles in the model space, or
            /// in the paper space of `sheet`.
            #[serde(default)]
            drawing: Option<String>,
            #[serde(default)]
            sheet: Option<usize>,
            #[serde(default)]
            handles: Vec<Handle>,
        },
        "symbol.place" => Place {
            symbol: String,
            /// Where its base point goes, in the sketch's millimeters or
            /// the drawing space's unit.
            at: [f64; 2],
            /// Radians, counter-clockwise.
            #[serde(default)]
            angle: f64,
            #[serde(default)]
            sketch: Option<FeatureUid>,
            #[serde(default)]
            drawing: Option<String>,
            #[serde(default)]
            sheet: Option<usize>,
            /// Attribute values by tag (a drawing's); those left out take
            /// their defaults.
            #[serde(default)]
            values: BTreeMap<String, String>,
        },
        "symbol.update" => Update {
            /// A placed symbol of a drawing, by its reference …
            #[serde(default)]
            drawing: Option<String>,
            #[serde(default)]
            sheet: Option<usize>,
            #[serde(default)]
            handle: Option<Handle>,
            /// … or of a sketch, by its block instance.
            #[serde(default)]
            sketch: Option<FeatureUid>,
            #[serde(default)]
            instance: Option<ConstraintUid>,
        },
        "symbol.edit" => Edit {
            library: String,
            ids: Vec<String>,
            /// A new name, of one symbol.
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            group: Option<String>,
            #[serde(default)]
            words: Option<String>,
        },
        "symbol.delete" => Delete { library: String, ids: Vec<String> },
        "symbol.copy" => Copy {
            from: String,
            ids: Vec<String>,
            to: String,
            #[serde(default)]
            clash: Clash,
        },
        "symbol.import" => Import {
            library: String,
            /// The library file.
            path: String,
            #[serde(default)]
            clash: Clash,
        },
        "symbol.export" => Export {
            library: String,
            path: String,
            /// The symbols to write; all of the library when left out.
            #[serde(default)]
            ids: Option<Vec<String>>,
        },
    }
}

/// The `symbols` query: the libraries and what a search finds in them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SymbolsQuery {
    /// The libraries looked in; all three when left out.
    #[serde(default)]
    libraries: Option<Vec<String>>,
    /// The words searched; every symbol when left out.
    #[serde(default)]
    text: String,
    /// What the UI shows for the MitCad library's names and groups, by the
    /// English text, so that they are found as shown.
    #[serde(default)]
    shown: Shown,
    /// The symbols used last (`library:id`), the last first.
    #[serde(default)]
    used: Vec<String>,
    /// The most symbols listed.
    #[serde(default)]
    limit: Option<usize>,
}

/// The `symbol_picture` query: a symbol drawn for a list or for the
/// pointer.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SymbolPictureQuery {
    symbol: String,
    /// How many pixels across it is painted (200 when left out).
    #[serde(default)]
    pixels: Option<f64>,
    /// Also what a sketch takes of it (`outline`, in millimeters).
    #[serde(default)]
    sketch: bool,
}

/// The `symbol_selection` query: what Export as Symbol starts with.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SymbolSelectionQuery {
    #[serde(default)]
    sketch: Option<FeatureUid>,
    #[serde(default)]
    items: Vec<String>,
    #[serde(default)]
    drawing: Option<String>,
    #[serde(default)]
    sheet: Option<usize>,
    #[serde(default)]
    handles: Vec<Handle>,
    /// The base point the picture is about; when left out the selection's
    /// middle, or its block's own.
    #[serde(default)]
    base: Option<[f64; 2]>,
    #[serde(default)]
    pixels: Option<f64>,
}

/// The `symbol_origin` query: the symbols placed blocks of a selection
/// come from.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SymbolOriginQuery {
    #[serde(default)]
    sketch: Option<FeatureUid>,
    #[serde(default)]
    instances: Vec<ConstraintUid>,
    #[serde(default)]
    drawing: Option<String>,
    #[serde(default)]
    sheet: Option<usize>,
    #[serde(default)]
    handles: Vec<Handle>,
}

/// The `symbol_import` query: what a library file would bring.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SymbolImportQuery {
    library: String,
    path: String,
}

fn failed(error: ModelError) -> ApiError {
    ApiError(error.to_string())
}

fn library_of(key: &str) -> Result<SymbolLibrary, ApiError> {
    SymbolLibrary::of_key(key)
        .ok_or_else(|| ApiError(format!("{key} is no symbol library: design, my or mitcad")))
}

/// A library that can be changed: not MitCad's.
fn own_library(key: &str) -> Result<SymbolLibrary, ApiError> {
    match library_of(key)? {
        SymbolLibrary::Mitcad => Err(ApiError(
            "The MitCad library is read only: copy its symbols into your own library.".to_owned(),
        )),
        library => Ok(library),
    }
}

/// The symbols of a library as they are now.
fn symbols_in<K: Kernel>(doc: &Document<K>, library: SymbolLibrary) -> Vec<Arc<Symbol>> {
    match library {
        SymbolLibrary::Design => doc.symbols().to_vec(),
        SymbolLibrary::My => symbol_library::load().symbols,
        SymbolLibrary::Mitcad => standard::symbols(),
    }
}

/// Finds a symbol by a text; My Library is read only when it is looked in.
fn find(design: &[Arc<Symbol>], text: &str) -> Result<(SymbolLibrary, Arc<Symbol>), String> {
    for library in SymbolLibrary::ALL {
        let symbols = match library {
            SymbolLibrary::Design => design.to_vec(),
            SymbolLibrary::My => symbol_library::load().symbols,
            SymbolLibrary::Mitcad => standard::symbols(),
        };
        if let Some((library, symbol)) = symbols::named(&[(library, symbols)], text) {
            return Ok((library, symbol.clone()));
        }
    }
    Err("The libraries have no symbol of that name.".to_owned())
}

fn wanted<K: Kernel>(
    doc: &Document<K>,
    text: &str,
) -> Result<(SymbolLibrary, Arc<Symbol>), ApiError> {
    find(doc.symbols(), text).map_err(ApiError)
}

fn by_id<'a>(symbols: &'a [Arc<Symbol>], id: &str) -> Result<&'a Arc<Symbol>, ApiError> {
    symbols
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| ApiError("The library has no such symbol any more.".to_owned()))
}

/// The library's symbol of a name, in any case.
fn of_name<'a>(symbols: &'a [Arc<Symbol>], name: &str) -> Option<&'a Arc<Symbol>> {
    let lower = name.to_lowercase();
    symbols.iter().find(|s| s.name.to_lowercase() == lower)
}

fn free_name(symbols: &[Arc<Symbol>], name: &str) -> String {
    (2u32..)
        .map(|n| format!("{name} ({n})"))
        .find(|n| of_name(symbols, n).is_none())
        .expect("the numbers go on")
}

const NAME_TAKEN: &str =
    "The library has a symbol of that name already: replace it, or give another name.";

/// The sheet's views for a True Size symbol on `sheet`, and the scales of
/// the drawing's model space views for a Paper Size one.
pub(super) fn places<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    sheets: impl IntoIterator<Item = usize>,
) -> SymbolPlaces {
    let mut out = SymbolPlaces {
        views: BTreeMap::new(),
        factors: drawing.model_view_factors(),
    };
    let mm = drawing.drafting.units().mm_per_unit().unwrap_or(1.0);
    for si in sheets {
        let Some(sheet) = drawing.sheets.get(si) else {
            continue;
        };
        let Some(key) = sheet.paper.clone() else {
            continue;
        };
        let mut views: Vec<SymbolView> = Vec::new();
        // A model space view's frame; the others' boxes as they are drawn.
        let mut drawn = Vec::new();
        for v in sheet.views.iter().filter(|v| !v.hidden) {
            match v.subject.as_ref().and_then(|s| s.model_space()) {
                Some((window, scale, _)) => {
                    let half = [
                        window.width() * scale * mm / 2.0,
                        window.height() * scale * mm / 2.0,
                    ];
                    views.push(SymbolView {
                        rect: Rect::new(
                            [v.place[0] - half[0], v.place[1] - half[1]],
                            [v.place[0] + half[0], v.place[1] + half[1]],
                        ),
                        scale,
                    });
                }
                None => drawn.push(v),
            }
        }
        if !drawn.is_empty() {
            let evaluated = doc.evaluate_views(drawing, si);
            for v in drawn {
                let bounds = evaluated
                    .index_of
                    .get(&v.id)
                    .map(|i| evaluated.views[*i].sheet_box())
                    .filter(|b| !b.is_empty());
                views.push(SymbolView {
                    // One that cannot be drawn: where it stands.
                    rect: bounds
                        .map_or_else(|| Rect::new(v.place, v.place), |b| Rect::new(b.min, b.max)),
                    scale: sheet.scale(v.id),
                });
            }
        }
        for v in sheet.linked.iter().filter(|v| !v.hidden) {
            if let Some(scale) = v.scale {
                views.push(SymbolView {
                    rect: Rect::new(v.place, v.place),
                    scale,
                });
            }
        }
        out.views.insert(key, views);
    }
    out
}

/// What Add Symbol on the drafting command line works with: the libraries,
/// read when a name is typed, and the places of the space it runs in.
pub(super) fn source<K: Kernel>(doc: &Document<K>, places: SymbolPlaces) -> SymbolSource {
    let design = doc.symbols().to_vec();
    SymbolSource::new(move |text| find(&design, text), places)
}

/// Changes a library: This Design as one undo step, My Library's files.
fn store<K: Kernel>(
    doc: &mut Document<K>,
    library: SymbolLibrary,
    label: String,
    put: Vec<Symbol>,
    gone: &[String],
) -> Result<(), ApiError> {
    match library {
        SymbolLibrary::Design => {
            let mut all = doc.symbols().to_vec();
            all.retain(|s| !gone.contains(&s.id));
            for symbol in put {
                match all.iter_mut().find(|s| s.id == symbol.id) {
                    Some(old) => *old = Arc::new(symbol),
                    None => all.push(Arc::new(symbol)),
                }
            }
            doc.set_symbols(label, all).map_err(failed)
        }
        SymbolLibrary::My => {
            for symbol in &put {
                symbol_library::save(symbol).map_err(ApiError)?;
            }
            for id in gone {
                symbol_library::remove(id).map_err(ApiError)?;
            }
            Ok(())
        }
        SymbolLibrary::Mitcad => Err(ApiError("The MitCad library is read only.".to_owned())),
    }
}

fn symbol_json(library: SymbolLibrary, s: &Symbol) -> Value {
    json!({
        "library": library.key(),
        "id": s.id,
        "version": s.version,
        "name": s.name,
        "group": s.group,
        "words": s.words,
        "size": s.size,
    })
}

/// Puts symbols of another library or a file among `symbols` as `clash`
/// says: what is written, and how many of each. The ids stay those of the
/// symbols replaced; a new symbol keeps its own where it is free and
/// `keep_ids` (a file's: the same library on another computer), else gets
/// a new one.
fn merged(
    symbols: &[Arc<Symbol>],
    incoming: Vec<Symbol>,
    clash: Clash,
    keep_ids: bool,
) -> Result<(Vec<Symbol>, Value), ApiError> {
    let mut all = symbols.to_vec();
    let mut put: Vec<Symbol> = Vec::new();
    let (mut added, mut replaced, mut skipped) = (0, 0, 0);
    for mut symbol in incoming {
        let label = symbol.label().checked().map_err(ApiError)?;
        symbol.name = label.name;
        symbol.group = label.group;
        symbol.words = label.words;
        match (of_name(&all, &symbol.name).cloned(), clash) {
            (Some(_), Clash::Refuse) => return Err(ApiError(NAME_TAKEN.to_owned())),
            (Some(_), Clash::Skip) => {
                skipped += 1;
                continue;
            }
            (Some(old), Clash::Replace) => {
                symbol.id = old.id.clone();
                symbol.version = if symbol.same_drawing(&old) {
                    old.version
                } else {
                    old.version.max(symbol.version) + 1
                };
                all.retain(|s| s.id != old.id);
                put.retain(|s| s.id != old.id);
                replaced += 1;
            }
            (taken, _) => {
                if taken.is_some() {
                    symbol.name = free_name(&all, &symbol.name);
                }
                let free = valid_id(&symbol.id) && !all.iter().any(|s| s.id == symbol.id);
                if !(keep_ids && free) {
                    symbol.id = new_id(|id| all.iter().any(|s| s.id == id));
                }
                added += 1;
            }
        }
        all.push(Arc::new(symbol.clone()));
        put.push(symbol);
    }
    let done = json!({"added": added, "replaced": replaced, "skipped": skipped});
    Ok((put, done))
}

fn items_of(items: &[String]) -> Result<Vec<Item>, ApiError> {
    items
        .iter()
        .map(|i| i.parse::<Item>())
        .collect::<Result<_, _>>()
        .map_err(ApiError)
}

/// An item as the commands name it.
fn item_text(item: &Item) -> String {
    match item {
        Item::Entity(r) => r.to_string(),
        Item::Text(t) => format!("t{}", t.0),
        Item::Constraint(k) => k.to_string(),
    }
}

/// A selection of a sketch or a drawing.
enum Selection<'a> {
    Sketch(FeatureUid, &'a [String]),
    Drawing(&'a str, Option<usize>, &'a [Handle]),
}

fn selection<'a>(
    sketch: Option<FeatureUid>,
    items: &'a [String],
    drawing: Option<&'a str>,
    sheet: Option<usize>,
    handles: &'a [Handle],
) -> Result<Selection<'a>, ApiError> {
    match (sketch, drawing) {
        (Some(sketch), None) if !items.is_empty() => Ok(Selection::Sketch(sketch, items)),
        (None, Some(drawing)) if !handles.is_empty() => {
            Ok(Selection::Drawing(drawing, sheet, handles))
        }
        (Some(_), None) | (None, Some(_)) => Err(ApiError(
            "Select the lines and texts of the symbol first.".to_owned(),
        )),
        _ => Err(ApiError(
            "a symbol is made of a sketch's items or of a drawing's handles".to_owned(),
        )),
    }
}

/// A selection as a symbol without an id, and its base point.
fn made<K: Kernel>(
    doc: &Document<K>,
    selection: &Selection<'_>,
    base: Option<[f64; 2]>,
    label: &SymbolLabel,
) -> Result<(Symbol, [f64; 2]), ApiError> {
    match selection {
        Selection::Drawing(drawing, sheet, handles) => {
            let drawing = doc.find_drawing(drawing)?;
            let space = drawing.space_id(*sheet).map_err(ApiError)?;
            let drafting = drawing
                .drafting
                .get()
                .ok_or_else(|| ApiError("The drawing has nothing drawn in it.".to_owned()))?;
            let base = base
                .or_else(|| symbols::default_base(drafting, &space, handles))
                .unwrap_or_default();
            let symbol = symbols::from_drafting(drafting, &space, handles, Some(base), label)
                .map_err(ApiError)?;
            Ok((symbol, base))
        }
        Selection::Sketch(sketch, items) => {
            let items = items_of(items)?;
            let lone = doc.lone_sketch_block(*sketch, &items);
            let drawn: Vec<String> = doc
                .without_instance_frames(*sketch, &items)
                .iter()
                .map(item_text)
                .collect();
            let (_, clip) = super::drafting_sketch::sketch_of(doc, *sketch, Some(&drawn))?;
            let mut scratch = Drafting::new();
            let handles = clipboard::paste(&mut scratch, &SpaceId::Model, &clip, clip.base)
                .map_err(ApiError)?;
            let base = base
                .or_else(|| lone.as_ref().map(|l| l.at))
                .or_else(|| symbols::default_base(&scratch, &SpaceId::Model, &handles))
                .unwrap_or_default();
            // One block instance with its own base point gives its block,
            // which lies unturned.
            if let Some(l) = &lone
                && l.at == base
                && l.angle != 0.0
            {
                let unturned = Similarity::rotation(l.at, -l.angle);
                modify::transform(&mut scratch, &SpaceId::Model, &handles, &unturned, false)
                    .map_err(ApiError)?;
            }
            let mut symbol =
                symbols::from_drafting(&scratch, &SpaceId::Model, &handles, Some(base), label)
                    .map_err(ApiError)?;
            symbol.sketch = doc
                .sketch_symbol_form(*sketch, &items, base, &symbol.name)
                .map_err(failed)?
                .map(|form| -> Result<SketchForm, ApiError> {
                    Ok(SketchForm {
                        blocks: serde_json::to_value(&form.blocks)
                            .map_err(|e| ApiError(e.to_string()))?,
                        left_out: form.left_out,
                    })
                })
                .transpose()?;
            Ok((symbol, base))
        }
    }
}

/// Runs a command of this family.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: SymbolCommand,
) -> Result<Value, ApiError> {
    match command {
        SymbolCommand::Add {
            library,
            name,
            group,
            words,
            size,
            base,
            replace,
            sketch,
            items,
            drawing,
            sheet,
            handles,
        } => {
            let library = own_library(library.as_deref().unwrap_or("design"))?;
            let from = selection(sketch, &items, drawing.as_deref(), sheet, &handles)?;
            let there = symbols_in(doc, library);
            let old = of_name(&there, name.trim()).cloned();
            let kept = old.as_ref().map(|s| s.label()).unwrap_or_default();
            let label = SymbolLabel {
                name,
                group: group.unwrap_or(kept.group),
                words: words.unwrap_or(kept.words),
                size: size.unwrap_or(kept.size),
            };
            let (mut symbol, base) = made(doc, &from, base, &label)?;
            match &old {
                Some(_) if !replace => return Err(ApiError(NAME_TAKEN.to_owned())),
                Some(old) => {
                    symbol.id = old.id.clone();
                    symbol.version = old.version + 1;
                }
                None => symbol.id = new_id(|id| there.iter().any(|s| s.id == id)),
            }
            let label = if old.is_some() {
                format!("Replace the symbol {}", symbol.name)
            } else {
                format!("Export {} as Symbol", symbol.name)
            };
            let mut out = symbol_json(library, &symbol);
            out["replaced"] = json!(old.is_some());
            out["base"] = json!(base);
            out["left_out"] = json!(symbol.clip.left_out);
            store(doc, library, label, vec![symbol], &[])?;
            Ok(out)
        }
        SymbolCommand::Place {
            symbol,
            at,
            angle,
            sketch,
            drawing,
            sheet,
            values,
        } => {
            let (library, symbol) = wanted(doc, &symbol)?;
            if !(at.iter().all(|v| v.is_finite()) && angle.is_finite()) {
                return Err(ApiError("The insertion point is not a point.".to_owned()));
            }
            match (sketch, drawing) {
                (Some(sketch), None) => {
                    let placed = doc
                        .place_sketch_symbol(sketch, library, &symbol, at, angle)
                        .map_err(failed)?;
                    let mut out = super::sketch_blocks::answer(doc, &placed.edit);
                    out["left_out"] = json!(placed.left_out);
                    out["symbol"] = symbol_json(library, &symbol);
                    Ok(super::sketch::with_shown_texts(out))
                }
                (None, Some(drawing)) => {
                    let old = doc.find_drawing(&drawing)?;
                    let uid = old.uid;
                    let label = format!("Add Symbol {}", symbol.name);
                    let mut changed = old.clone();
                    // The space made when it has none yet.
                    changed.space_mut(sheet).map_err(ApiError)?;
                    let space = changed.space_id(sheet).map_err(ApiError)?;
                    let places = places(doc, &changed, sheet);
                    let drafting = changed.drafting_for_commands().map_err(ApiError)?;
                    let spec = PlaceSpec {
                        at,
                        rotation: angle,
                        values,
                    };
                    let placed = drafting
                        .place_symbol(&space, library, &symbol, &spec, &places)
                        .map_err(ApiError)?;
                    let block = drafting
                        .tables
                        .blocks
                        .get(placed.block)
                        .map(|b| b.name.clone());
                    doc.set_drawing(uid, label, changed)?;
                    Ok(json!({
                        "drawing": uid,
                        "handle": placed.handle,
                        "block": block,
                        "view_scale": placed.view_scale,
                        "symbol": symbol_json(library, &symbol),
                    }))
                }
                _ => Err(ApiError(
                    "a symbol is placed in a sketch or in a drawing".to_owned(),
                )),
            }
        }
        SymbolCommand::Update {
            drawing,
            sheet,
            handle,
            sketch,
            instance,
        } => match (drawing, handle, sketch, instance) {
            (Some(drawing), Some(handle), None, None) => {
                update_in_drawing(doc, &drawing, sheet, handle)
            }
            (None, None, Some(sketch), Some(instance)) => update_in_sketches(doc, sketch, instance),
            _ => Err(ApiError(
                "an update names a drawing's reference or a sketch's block instance".to_owned(),
            )),
        },
        SymbolCommand::Edit {
            library,
            ids,
            name,
            group,
            words,
        } => {
            let library = own_library(&library)?;
            let there = symbols_in(doc, library);
            if name.is_some() && ids.len() > 1 {
                return Err(ApiError("Rename one symbol at a time.".to_owned()));
            }
            let undo = match ids.as_slice() {
                [] => return Err(ApiError("Select the symbols to edit.".to_owned())),
                [one] => format!("Edit the symbol {}", by_id(&there, one)?.name),
                _ => "Edit Symbols".to_owned(),
            };
            let mut put = Vec::with_capacity(ids.len());
            for id in &ids {
                let mut symbol = Symbol::clone(by_id(&there, id)?);
                let label = SymbolLabel {
                    name: name.clone().unwrap_or_else(|| symbol.name.clone()),
                    group: group.clone().unwrap_or_else(|| symbol.group.clone()),
                    words: words.clone().unwrap_or_else(|| symbol.words.clone()),
                    size: symbol.size,
                }
                .checked()
                .map_err(ApiError)?;
                if of_name(&there, &label.name).is_some_and(|s| s.id != *id) {
                    return Err(ApiError(NAME_TAKEN.to_owned()));
                }
                symbol.name = label.name;
                symbol.group = label.group;
                symbol.words = label.words;
                put.push(symbol);
            }
            let edited: Vec<Value> = put.iter().map(|s| symbol_json(library, s)).collect();
            store(doc, library, undo, put, &[])?;
            Ok(json!({"symbols": edited}))
        }
        SymbolCommand::Delete { library, ids } => {
            let library = own_library(&library)?;
            let there = symbols_in(doc, library);
            for id in &ids {
                by_id(&there, id)?;
            }
            let label = match ids.as_slice() {
                [] => return Err(ApiError("Select the symbols to delete.".to_owned())),
                [one] => format!("Delete the symbol {}", by_id(&there, one)?.name),
                _ => "Delete Symbols".to_owned(),
            };
            store(doc, library, label, Vec::new(), &ids)?;
            Ok(json!({"deleted": ids.len()}))
        }
        SymbolCommand::Copy {
            from,
            ids,
            to,
            clash,
        } => {
            let (from, to) = (library_of(&from)?, own_library(&to)?);
            if from == to {
                return Err(ApiError("Choose another library to copy to.".to_owned()));
            }
            let there = symbols_in(doc, from);
            let copies = ids
                .iter()
                .map(|id| by_id(&there, id).map(|s| Symbol::clone(s)))
                .collect::<Result<Vec<_>, _>>()?;
            if copies.is_empty() {
                return Err(ApiError("Select the symbols to copy.".to_owned()));
            }
            let (put, done) = merged(&symbols_in(doc, to), copies, clash, false)?;
            if !put.is_empty() {
                store(doc, to, "Copy Symbols".to_owned(), put, &[])?;
            }
            Ok(done)
        }
        SymbolCommand::Import {
            library,
            path,
            clash,
        } => {
            let library = own_library(&library)?;
            let incoming = read_file(&path)?;
            let (put, done) = merged(&symbols_in(doc, library), incoming, clash, true)?;
            if !put.is_empty() {
                store(doc, library, "Import Symbols".to_owned(), put, &[])?;
            }
            Ok(done)
        }
        SymbolCommand::Export { library, path, ids } => {
            let library = library_of(&library)?;
            let there = symbols_in(doc, library);
            let chosen: Vec<Symbol> = match &ids {
                None => there.iter().map(|s| Symbol::clone(s)).collect(),
                Some(ids) => ids
                    .iter()
                    .map(|id| by_id(&there, id).map(|s| Symbol::clone(s)))
                    .collect::<Result<_, _>>()?,
            };
            if chosen.is_empty() {
                return Err(ApiError("The library has no symbols to export.".to_owned()));
            }
            let text = library_text(library.title(), &chosen).map_err(ApiError)?;
            std::fs::write(Path::new(&path), text)
                .map_err(|_| ApiError("The library file could not be written.".to_owned()))?;
            Ok(json!({"exported": chosen.len(), "path": path}))
        }
    }
}

fn read_file(path: &str) -> Result<Vec<Symbol>, ApiError> {
    let path = Path::new(path);
    if std::fs::metadata(path).is_ok_and(|m| m.len() > symbol_library::MAX_FILE) {
        return Err(ApiError(
            "The library file is too large to read.".to_owned(),
        ));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|_| ApiError("The library file could not be read.".to_owned()))?;
    read_library(&text).map_err(ApiError)
}

/// The library's present form of the symbol a mark names: in the mark's
/// library, else in another that has its id.
fn present<K: Kernel>(
    doc: &Document<K>,
    library: SymbolLibrary,
    id: &str,
) -> Result<(SymbolLibrary, Arc<Symbol>), ApiError> {
    [library]
        .into_iter()
        .chain(SymbolLibrary::ALL.into_iter().filter(|l| *l != library))
        .find_map(|l| {
            symbols_in(doc, l)
                .into_iter()
                .find(|s| s.id == id)
                .map(|s| (l, s))
        })
        .ok_or_else(|| {
            ApiError("The libraries no longer have the symbol this one was placed from.".to_owned())
        })
}

fn mark_of(drafting: &Drafting, space: &SpaceId, handle: Handle) -> Option<(Handle, SymbolMark)> {
    let EntityKind::Insert(insert) = &drafting.space(space)?.get(handle)?.kind else {
        return None;
    };
    let def = drafting.tables.blocks.get(insert.block)?;
    Some((insert.block, SymbolMark::of(&def.attached)?))
}

const NOT_PLACED: &str = "Select a symbol placed from a library.";

fn update_in_drawing<K: Kernel>(
    doc: &mut Document<K>,
    drawing: &str,
    sheet: Option<usize>,
    handle: Handle,
) -> Result<Value, ApiError> {
    let old = doc.find_drawing(drawing)?;
    let uid = old.uid;
    let space = old.space_id(sheet).map_err(ApiError)?;
    let (block, mark) = old
        .drafting
        .get()
        .and_then(|d| mark_of(d, &space, handle))
        .ok_or_else(|| ApiError(NOT_PLACED.to_owned()))?;
    let (library, symbol) = present(doc, mark.library, &mark.id)?;
    let mut changed = old.clone();
    // The views' scales only where a reference starts or stops following
    // them.
    let sheets = if symbol.size == mark.size {
        0..0
    } else {
        0..changed.sheets.len()
    };
    let places = places(doc, &changed, sheets);
    let drafting = changed.drafting_mut().map_err(ApiError)?;
    let updated = drafting
        .update_symbol(block, library, &symbol, &places)
        .map_err(ApiError)?;
    if updated {
        let label = format!("Update {} from Library", symbol.name);
        doc.set_drawing(uid, label, changed)?;
    }
    Ok(json!({
        "drawing": uid,
        "updated": updated,
        "symbol": symbol_json(library, &symbol),
    }))
}

/// The block of a sketch's instance and the symbol it was placed from.
fn sketch_mark<K: Kernel>(
    doc: &Document<K>,
    sketch: FeatureUid,
    instance: ConstraintUid,
) -> Option<(u32, SymbolLibrary, String, u32)> {
    let mitcad_model::features::FeatureDef::Sketch(def) = &doc.feature(sketch)?.def else {
        return None;
    };
    let block = def.blocks.iter().find(|b| b.id == instance)?.block;
    let origin = doc.sketch_block_symbol(block)?;
    Some((
        block,
        SymbolLibrary::of_key(&origin.library)?,
        origin.id.clone(),
        origin.version,
    ))
}

fn update_in_sketches<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    instance: ConstraintUid,
) -> Result<Value, ApiError> {
    let (block, library, id, _) =
        sketch_mark(doc, sketch, instance).ok_or_else(|| ApiError(NOT_PLACED.to_owned()))?;
    let (library, symbol) = present(doc, library, &id)?;
    let done = doc
        .update_sketch_symbol(block, library, &symbol)
        .map_err(failed)?;
    let (lost, left_out) = done.unwrap_or_default();
    Ok(json!({
        "sketch": sketch,
        "updated": done.is_some(),
        "lost": lost,
        "left_out": left_out,
        "symbol": symbol_json(library, &symbol),
    }))
}

/// Runs the `symbols` query.
pub(crate) fn list<K: Kernel>(doc: &Document<K>, query: &SymbolsQuery) -> Result<Value, ApiError> {
    let chosen: Vec<SymbolLibrary> = match &query.libraries {
        None => SymbolLibrary::ALL.to_vec(),
        Some(keys) => keys
            .iter()
            .map(|k| library_of(k))
            .collect::<Result<_, _>>()?,
    };
    let mut libraries = Vec::new();
    let mut all: Vec<(SymbolLibrary, Arc<Symbol>)> = Vec::new();
    for library in chosen {
        let (symbols, problems) = match library {
            SymbolLibrary::My => {
                let my = symbol_library::load();
                (my.symbols, my.problems)
            }
            other => (symbols_in(doc, other), Vec::new()),
        };
        let mut groups: Vec<&str> = symbols
            .iter()
            .map(|s| s.group.as_str())
            .filter(|g| !g.is_empty())
            .collect();
        groups.sort_by_key(|g| g.to_lowercase());
        groups.dedup();
        libraries.push(json!({
            "library": library.key(),
            "title": library.title(),
            "count": symbols.len(),
            "groups": groups,
            "read_only": library == SymbolLibrary::Mitcad,
            "problems": problems,
        }));
        all.extend(symbols.into_iter().map(|s| (library, s)));
    }
    let used = |i: usize| {
        let (library, symbol) = &all[i];
        query.used.iter().position(|u| {
            u.split_once(':')
                .is_some_and(|(l, id)| l == library.key() && id == symbol.id)
        })
    };
    let order = ranked(
        all.iter().map(|(_, s)| s.as_ref()),
        &query.text,
        &query.shown,
        used,
    );
    let found = order.len();
    let symbols: Vec<Value> = order
        .into_iter()
        .take(query.limit.unwrap_or(usize::MAX))
        .map(|i| {
            let (library, symbol) = &all[i];
            let mut out = symbol_json(*library, symbol);
            out["recent"] = json!(used(i));
            out["attributes"] = json!(
                symbol
                    .attributes()
                    .into_iter()
                    .map(|(tag, prompt, default)| json!({
                        "tag": tag,
                        "prompt": prompt,
                        "default": default,
                    }))
                    .collect::<Vec<_>>()
            );
            out
        })
        .collect();
    Ok(json!({"libraries": libraries, "found": found, "symbols": symbols}))
}

/// Runs `symbol_picture`: the symbol as `symbols` lists it, `rect` (two
/// corners in its block's units, the base point at the origin), `draw` (a
/// pen group as `drafting_preview` gives one), `mm_per_unit`; with
/// `sketch` the `outline` a sketch takes of it in millimeters and how much
/// of it is `left_out` there.
pub(crate) fn picture<K: Kernel>(
    doc: &Document<K>,
    query: &SymbolPictureQuery,
) -> Result<Value, ApiError> {
    let (library, symbol) = wanted(doc, &query.symbol)?;
    let drawn = symbols::picture(&symbol, query.pixels.unwrap_or(200.0)).map_err(ApiError)?;
    let mut out = symbol_json(library, &symbol);
    out["rect"] = json!([drawn.rect.min, drawn.rect.max]);
    out["draw"] = json!(drawn.draw);
    out["mm_per_unit"] = json!(symbol.clip.mm_per_unit.unwrap_or(1.0));
    if query.sketch {
        // As lines, whatever form it goes into the sketch in: the two draw
        // the same.
        let (drawing, _, left_out) = symbol.sketch_drawing();
        out["outline"] = json!(super::drafting_sketch::polylines(&drawing));
        out["left_out"] = json!(symbol.sketch.as_ref().map_or(left_out, |s| s.left_out));
    }
    Ok(out)
}

/// Runs `symbol_selection`: the selection's middle, or a block reference's
/// own base point (`base`), its picture (`rect`, `draw`, about that point),
/// how many of it cannot go into a symbol (`left_out`) and the `name` of a
/// block reference alone.
pub(crate) fn selection_json<K: Kernel>(
    doc: &Document<K>,
    query: &SymbolSelectionQuery,
) -> Result<Value, ApiError> {
    let from = selection(
        query.sketch,
        &query.items,
        query.drawing.as_deref(),
        query.sheet,
        &query.handles,
    )?;
    let label = SymbolLabel {
        name: "Symbol".to_owned(),
        ..SymbolLabel::default()
    };
    let (symbol, base) = made(doc, &from, query.base, &label)?;
    let drawn = symbols::picture(&symbol, query.pixels.unwrap_or(200.0)).map_err(ApiError)?;
    let name = match &from {
        Selection::Drawing(drawing, sheet, [only]) => {
            let drawing = doc.find_drawing(drawing)?;
            let space = drawing.space_id(*sheet).map_err(ApiError)?;
            drawing.drafting.get().and_then(|d| {
                let EntityKind::Insert(i) = &d.space(&space)?.get(*only)?.kind else {
                    return None;
                };
                d.tables
                    .blocks
                    .get(i.block)
                    .filter(|b| !b.anonymous)
                    .map(|b| b.name.clone())
            })
        }
        Selection::Sketch(sketch, items) => doc
            .lone_sketch_block(*sketch, &items_of(items)?)
            .map(|l| l.name),
        Selection::Drawing(..) => None,
    };
    Ok(json!({
        "base": base,
        "rect": [drawn.rect.min, drawn.rect.max],
        "draw": drawn.draw,
        "left_out": symbol.clip.left_out,
        "name": name,
    }))
}

/// Runs `symbol_origin`: each block of the selection placed from a library
/// (`handle` or `instance`) with the symbol's `library`, `id` and
/// `version`, its `name` there now and the `latest` version; null when no
/// library has it any more.
pub(crate) fn origin_json<K: Kernel>(
    doc: &Document<K>,
    query: &SymbolOriginQuery,
) -> Result<Value, ApiError> {
    let mut out: Vec<Value> = Vec::new();
    let mut add = |key: &str, of: Value, library: SymbolLibrary, id: &str, version: u32| {
        let now = present(doc, library, id).ok();
        out.push(json!({
            key: of,
            "library": library.key(),
            "id": id,
            "version": version,
            "name": now.as_ref().map(|(_, s)| s.name.clone()),
            "latest": now.as_ref().map(|(_, s)| s.version),
        }));
    };
    if let Some(sketch) = query.sketch {
        for instance in &query.instances {
            if let Some((_, library, id, version)) = sketch_mark(doc, sketch, *instance) {
                add("instance", json!(instance), library, &id, version);
            }
        }
    }
    if let Some(drawing) = &query.drawing {
        let drawing = doc.find_drawing(drawing)?;
        let space = drawing.space_id(query.sheet).map_err(ApiError)?;
        if let Some(d) = drawing.drafting.get() {
            for handle in &query.handles {
                if let Some((_, mark)) = mark_of(d, &space, *handle) {
                    add(
                        "handle",
                        json!(handle),
                        mark.library,
                        &mark.id,
                        mark.version,
                    );
                }
            }
        }
    }
    Ok(json!({"placed": out}))
}

/// Runs `symbol_import`: how many symbols the file has, and the names the
/// library has already.
pub(crate) fn import_json<K: Kernel>(
    doc: &Document<K>,
    query: &SymbolImportQuery,
) -> Result<Value, ApiError> {
    let there = symbols_in(doc, own_library(&query.library)?);
    let incoming = read_file(&query.path)?;
    let clashes: Vec<&str> = incoming
        .iter()
        .filter(|s| of_name(&there, &s.name).is_some())
        .map(|s| s.name.as_str())
        .collect();
    Ok(json!({"count": incoming.len(), "clashes": clashes}))
}
