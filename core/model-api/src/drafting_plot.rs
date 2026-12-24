// SPDX-License-Identifier: MIT
//! Plotting of 2D drafting (mitcad#4749; `reference/drafting.md` "2D drafting",
//! "Plotting"): the commands `drafting_page_setup` (a sheet's plot
//! settings, one undo step) and `drafting_plot_style_table` (a plot style
//! table file loaded into a drawing, one undo step), the query
//! `drafting_plot_setup`, and the sheets' plots that Export Drawing's PDF
//! and SVG draw ([`export_plots`]). The work is the drafting crate's
//! (`mitcad_drafting::plot`) and `mitcad_model_drawing::plot`'s.
//!
//! mitcad#5225: `drafting_plot_style_table` also makes (`create`), edits
//! (`table` and `edit`) and writes (`save`) tables; `drafting_plot_style_mode`
//! converts a drawing between color-dependent and named plot styles;
//! `drafting_current_plot_style` sets the plot style new entities take;
//! a sheet's `display_plot_styles` shows it as it plots.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::drawings::SheetDrawn;
use mitcad_model::Document;
use mitcad_model::drafting::layers::color_hex;
use mitcad_model::drafting::plot::edit::new_style_name;
use mitcad_model::drafting::plot::names::{
    convert_to_color, convert_to_named, current_style, set_current_style, style_names,
    style_ref_name, style_ref_of,
};
use mitcad_model::drafting::plot::{
    BUILTIN_TABLES, PageSetup, PlotPaper, PlotSettings, PlotStyle, PlotStyleTable, TableEdit,
    TableKind, color_dependent, find_page_setup, find_table, page_setups, read_table, settings_of,
    write_table,
};
use mitcad_model::drafting::{Color, Drafting};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::Drawing;
use mitcad_model_drawing::plot::{SheetPlot, plot_page, sheet_plot};
use mitcad_model_drawing::{Orientation, SheetSize};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingPlotCommand {
        "drafting_page_setup" => Setup {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// The sheet (from 0).
            sheet: usize,
            /// The defaults back first.
            #[serde(default)]
            reset: bool,
            /// A page setup of the drawing's file, by name, taken next.
            #[serde(default)]
            from: Option<String>,
            /// The plot style table by file name; empty for none.
            #[serde(default)]
            style_table: Option<String>,
            #[serde(default)]
            plot_styles: Option<bool>,
            #[serde(default)]
            lineweights: Option<bool>,
            #[serde(default)]
            scale_lineweights: Option<bool>,
            /// A named paper (`A3`, `ANSI_B`) or `{"width", "height"}` in
            /// millimeters.
            #[serde(default)]
            paper: Option<SheetSize>,
            /// A named paper's orientation; landscape by default.
            #[serde(default)]
            orientation: Option<Orientation>,
            #[serde(default)]
            fit: Option<bool>,
            /// Quarter turns counterclockwise on the paper, 0 to 3.
            #[serde(default)]
            quarter_turns: Option<u8>,
            /// The sheet shown as it plots (mitcad#5225).
            #[serde(default)]
            display_plot_styles: Option<bool>,
        },
        "drafting_plot_style_table" => Table {
            drawing: String,
            /// A `.ctb` or `.stb` file to load (a table of its name is
            /// replaced).
            #[serde(default)]
            path: Option<String>,
            /// A loaded table taken out, by file name.
            #[serde(default)]
            remove: Option<String>,
            /// A new table made in the drawing (mitcad#5225).
            #[serde(default)]
            create: Option<NewTable>,
            /// The table edited or saved, by file name: the drawing's, or
            /// MitCad's (edited as the drawing's copy); the one made when
            /// left out.
            #[serde(default)]
            table: Option<String>,
            /// What is changed of it.
            #[serde(default)]
            edit: Option<TableEdit>,
            /// A file it is written to, `.ctb` or `.stb` as its kind.
            #[serde(default)]
            save: Option<String>,
            /// A sheet (from 0) that plots with the table loaded or made,
            /// in the same undo step (mitcad#5225: the sheet panel's
            /// Load…).
            #[serde(default)]
            sheet: Option<usize>,
        },
        "drafting_plot_style_mode" => Mode {
            drawing: String,
            /// `named` or `color` (color-dependent).
            mode: StyleMode,
            /// To named: the color-dependent table whose colors become the
            /// named styles; to color: the color-dependent table the
            /// sheets plotting with a named one take (none when left out).
            #[serde(default)]
            table: Option<String>,
        },
        "drafting_current_plot_style" => Current {
            drawing: String,
            /// `ByLayer`, `ByBlock` or a named plot style.
            style: String,
        },
    }
}

/// A plot style table made (mitcad#5225).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewTable {
    /// Its file name; `.ctb` or `.stb` added as its kind.
    name: String,
    kind: TableKind,
    #[serde(default)]
    description: String,
}

/// A drawing's plot style mode (mitcad#5225).
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StyleMode {
    Named,
    Color,
}

/// The `drafting_plot_setup` query: a drawing's sheets' plot settings,
/// its file's page setups and the plot style tables there are.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingPlotSetupQuery {
    drawing: String,
    /// One sheet (from 0); every sheet when left out.
    #[serde(default)]
    sheet: Option<usize>,
    /// A plot style table, by file name, given whole with every style's
    /// properties (mitcad#5225).
    #[serde(default)]
    table: Option<String>,
}

fn err(text: impl Into<String>) -> ApiError {
    ApiError(text.into())
}

fn paper_json(paper: Option<&PlotPaper>) -> Value {
    match paper {
        Some(p) => json!({"name": p.name, "width": p.width, "height": p.height}),
        None => Value::Null,
    }
}

/// A sheet's settings as the answers give them, every field written.
fn settings_json(s: &PlotSettings) -> Value {
    json!({
        "style_table": s.style_table,
        "plot_styles": s.plot_styles,
        "lineweights": s.lineweights,
        "scale_lineweights": s.scale_lineweights,
        "paper": paper_json(s.paper.as_ref()),
        "fit": s.fit,
        "quarter_turns": s.rotation,
        "page_setup": s.page_setup,
        "display_plot_styles": s.display_plot_styles,
    })
}

fn page_setup_json(p: &PageSetup) -> Value {
    json!({
        "name": p.name,
        "source": p.source,
        "device": p.device,
        "paper": paper_json(p.paper.as_ref()),
        "margins": p.margins,
        "style_table": p.style_table,
        "plot_styles": p.plot_styles,
        "lineweights": p.lineweights,
        "scale_lineweights": p.scale_lineweights,
        "fit": p.fit,
        "quarter_turns": p.rotation,
        "display_plot_styles": p.display_plot_styles,
    })
}

fn kind_name(kind: TableKind) -> &'static str {
    match kind {
        TableKind::Color => "color",
        TableKind::Named => "named",
    }
}

fn table_json(t: &PlotStyleTable, builtin: bool) -> Value {
    json!({
        "name": t.name,
        "kind": kind_name(t.kind),
        "description": t.description,
        "styles": t.styles.len(),
        "builtin": builtin,
    })
}

/// The plot style tables a drawing's sheets can name: its own, then
/// MitCad's that it has none of the name of.
fn tables_json(drafting: &Drafting) -> Vec<Value> {
    let own = &drafting.tables.plot_style_tables;
    let mut out: Vec<Value> = own.iter().map(|t| table_json(t, false)).collect();
    for name in BUILTIN_TABLES {
        if !own.iter().any(|t| t.name.eq_ignore_ascii_case(name))
            && let Some(t) = PlotStyleTable::builtin(name)
        {
            out.push(table_json(&t, true));
        }
    }
    out
}

/// Whether a table's kind fits the drawing's plot style mode, in words
/// when it does not.
fn mode_warning(drafting: &Drafting, table: &PlotStyleTable) -> Option<String> {
    let color = color_dependent(&drafting.header);
    match (color, table.kind) {
        (true, TableKind::Named) => Some(format!(
            "“{}” is a named plot style table and the drawing uses color-dependent plot \
             styles: every object plots with the table's Normal style.",
            table.name
        )),
        (false, TableKind::Color) => Some(format!(
            "“{}” is a color-dependent plot style table and the drawing uses named plot \
             styles: objects plot by their color's style.",
            table.name
        )),
        _ => None,
    }
}

/// Changes a drawing as one undo step: `edit` on a copy, its result with
/// `drawing` added.
fn change<K: Kernel>(
    doc: &mut Document<K>,
    text: &str,
    label: impl FnOnce(&Drawing) -> String,
    edit: impl FnOnce(&mut Drawing) -> Result<Value, ApiError>,
) -> Result<Value, ApiError> {
    let old = doc.find_drawing(text)?;
    let uid = old.uid;
    let label = label(old);
    let mut changed = old.clone();
    let mut result = edit(&mut changed)?;
    doc.set_drawing(uid, label, changed)?;
    if let Value::Object(fields) = &mut result {
        fields.insert("drawing".to_owned(), json!(uid));
    }
    Ok(result)
}

/// Runs a command of the family as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingPlotCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingPlotCommand::Setup {
            drawing,
            sheet,
            reset,
            from,
            style_table,
            plot_styles,
            lineweights,
            scale_lineweights,
            paper,
            orientation,
            fit,
            quarter_turns,
            display_plot_styles,
        } => change(
            doc,
            &drawing,
            |d| format!("Page Setup of {}", d.name),
            |d| {
                if sheet >= d.sheets.len() {
                    return Err(err(format!("{} has no sheet {sheet}", d.name)));
                }
                if quarter_turns.is_some_and(|q| q > 3) {
                    return Err(err("quarter_turns is 0, 1, 2 or 3"));
                }
                let key = d.paper_key(sheet);
                let drafting = d.drafting_mut().map_err(ApiError)?;
                let mut s = if reset {
                    PlotSettings::default()
                } else {
                    settings_of(drafting, &key)
                };
                if let Some(name) = &from {
                    let Some(setup) = find_page_setup(drafting, name) else {
                        return Err(err(format!(
                            "The drawing's file has no page setup “{}”.",
                            name.trim()
                        )));
                    };
                    s = setup.settings();
                }
                if let Some(name) = style_table {
                    let name = name.trim().to_owned();
                    if !name.is_empty() && find_table(drafting, &name).is_none() {
                        return Err(err(format!(
                            "The drawing has no plot style table “{name}”: load it first."
                        )));
                    }
                    s.style_table = name;
                }
                if let Some(v) = plot_styles {
                    s.plot_styles = v;
                }
                if let Some(v) = lineweights {
                    s.lineweights = v;
                }
                if let Some(v) = scale_lineweights {
                    s.scale_lineweights = v;
                }
                if let Some(size) = paper {
                    let (width, height) = if size.is_custom() {
                        size.landscape()
                    } else {
                        size.oriented(orientation.unwrap_or_default())
                    };
                    s.paper = Some(PlotPaper {
                        name: size.name(),
                        width,
                        height,
                    });
                }
                if let Some(v) = fit {
                    s.fit = v;
                }
                if let Some(q) = quarter_turns {
                    s.rotation = q;
                }
                if let Some(v) = display_plot_styles {
                    s.display_plot_styles = v;
                }
                let warnings: Vec<String> = find_table(drafting, &s.style_table)
                    .and_then(|t| mode_warning(drafting, &t))
                    .into_iter()
                    .collect();
                let answer = settings_json(&s);
                if s == PlotSettings::default() {
                    drafting.tables_mut().plot_settings.remove(&key);
                } else {
                    drafting.tables_mut().plot_settings.insert(key, s);
                }
                Ok(json!({"sheet": sheet, "settings": answer, "warnings": warnings}))
            },
        ),
        DraftingPlotCommand::Table {
            drawing,
            path,
            remove,
            create,
            table,
            edit,
            save,
            sheet,
        } => style_table(
            doc,
            &drawing,
            TableArgs {
                path,
                remove,
                create,
                table,
                edit,
                save,
                sheet,
            },
        ),
        DraftingPlotCommand::Mode {
            drawing,
            mode,
            table,
        } => change(
            doc,
            &drawing,
            |d| format!("Plot Style Mode of {}", d.name),
            |d| {
                let drafting = d.drafting_mut().map_err(ApiError)?;
                let found = match table.as_deref().map(str::trim) {
                    Some(name) if !name.is_empty() => match find_table(drafting, name) {
                        Some(t) => Some(t),
                        None => {
                            return Err(err(format!(
                                "The drawing has no plot style table “{name}”: load it first."
                            )));
                        }
                    },
                    _ => None,
                };
                let done = match mode {
                    StyleMode::Named => {
                        let Some(ctb) = found else {
                            return Err(err(
                                "Converting to named plot styles takes a color-dependent plot \
                                 style table (table): its colors become the named styles.",
                            ));
                        };
                        convert_to_named(drafting, &ctb).map_err(ApiError)?
                    }
                    StyleMode::Color => {
                        let name = found.map(|t| t.name).unwrap_or_default();
                        convert_to_color(drafting, &name).map_err(ApiError)?
                    }
                };
                Ok(json!({
                    "color_dependent": color_dependent(&drafting.header),
                    "table": done.table,
                    "layers": done.layers,
                    "entities": done.entities,
                    "sheets": done.sheets,
                    "tables": tables_json(drafting),
                }))
            },
        ),
        DraftingPlotCommand::Current { drawing, style } => change(
            doc,
            &drawing,
            |d| format!("Current Plot Style of {}", d.name),
            |d| {
                let drafting = d.drafting_mut().map_err(ApiError)?;
                if color_dependent(&drafting.header) {
                    return Err(err(
                        "The drawing uses color-dependent plot styles: objects plot by their \
                         color. Convert the drawing to named plot styles first.",
                    ));
                }
                let name = new_style_name(&style).map_err(ApiError)?;
                let current = style_ref_of(drafting, &name);
                set_current_style(drafting.header_mut(), current);
                Ok(json!({"style": style_ref_name(drafting, current)}))
            },
        ),
    }
}

/// What `drafting_plot_style_table` is asked besides its drawing.
struct TableArgs {
    path: Option<String>,
    remove: Option<String>,
    create: Option<NewTable>,
    table: Option<String>,
    edit: Option<TableEdit>,
    save: Option<String>,
    sheet: Option<usize>,
}

/// A table file's bytes read as a table named as the file.
fn table_file(path: &str) -> Result<PlotStyleTable, ApiError> {
    let bytes = std::fs::read(path).map_err(|e| err(format!("cannot read {path}: {e}")))?;
    let name = std::path::Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
        .to_owned();
    read_table(&bytes, &name)
        .map_err(|e| err(format!("{name} cannot be read as a plot style table: {e}.")))
}

/// Runs `drafting_plot_style_table`: a table loaded, taken out, made or
/// edited as one undo step, then written to a file when asked.
fn style_table<K: Kernel>(
    doc: &mut Document<K>,
    drawing: &str,
    a: TableArgs,
) -> Result<Value, ApiError> {
    // The file is read, and the new table made, before the drawing is
    // touched.
    let loaded = match &a.path {
        Some(path) => Some(table_file(path)?),
        None => None,
    };
    let created = match &a.create {
        Some(c) => Some(PlotStyleTable::new_table(&c.name, c.kind, &c.description).map_err(err)?),
        None => None,
    };
    let target = a
        .table
        .as_deref()
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .or_else(|| created.as_ref().map(|t| t.name.clone()));
    let changes = loaded.is_some() || a.remove.is_some() || created.is_some() || a.edit.is_some();
    if !changes && a.save.is_none() {
        return Err(err(
            "give a plot style table's path to load, one to remove, one to create, or a table \
             to edit or save",
        ));
    }
    if (a.edit.is_some() || a.save.is_some()) && target.is_none() {
        return Err(err("name the plot style table to edit or save (table)"));
    }
    // The table a sheet takes: the one loaded, else the one made.
    let taken = loaded.as_ref().or(created.as_ref()).map(|t| t.name.clone());
    if a.sheet.is_some() && taken.is_none() {
        return Err(err(
            "a sheet takes a plot style table loaded (path) or made (create)",
        ));
    }
    let mut answer = if changes {
        let target = target.clone();
        let edit = a.edit;
        let remove = a.remove;
        let sheet = a.sheet;
        change(
            doc,
            drawing,
            |d| format!("Plot Style Tables of {}", d.name),
            |d| {
                let key = match sheet {
                    Some(si) if si >= d.sheets.len() => {
                        return Err(err(format!("{} has no sheet {si}", d.name)));
                    }
                    Some(si) => Some(d.paper_key(si)),
                    None => None,
                };
                let drafting = d.drafting_mut().map_err(ApiError)?;
                let mut removed = false;
                if let Some(name) = &remove {
                    let tables = &mut drafting.tables_mut().plot_style_tables;
                    let before = tables.len();
                    tables.retain(|t| !t.name.eq_ignore_ascii_case(name.trim()));
                    removed = tables.len() < before;
                    if !removed {
                        return Err(err(format!(
                            "The drawing has no plot style table “{}” of its own.",
                            name.trim()
                        )));
                    }
                }
                let mut loaded_json = Value::Null;
                if let Some(table) = loaded {
                    let tables = &mut drafting.tables_mut().plot_style_tables;
                    tables.retain(|t| !t.name.eq_ignore_ascii_case(&table.name));
                    loaded_json = table_json(&table, false);
                    tables.push(table);
                }
                let mut created_json = Value::Null;
                if let Some(table) = created {
                    let own = &drafting.tables.plot_style_tables;
                    if own.iter().any(|t| t.name.eq_ignore_ascii_case(&table.name)) {
                        return Err(err(format!(
                            "The drawing has a plot style table “{}” already.",
                            table.name
                        )));
                    }
                    created_json = table_json(&table, false);
                    drafting.tables_mut().plot_style_tables.push(table);
                }
                let mut edited = Value::Null;
                if let (Some(edit), Some(name)) = (&edit, &target) {
                    let own = drafting
                        .tables
                        .plot_style_tables
                        .iter()
                        .position(|t| t.name.eq_ignore_ascii_case(name));
                    let at = match own {
                        Some(at) => at,
                        None => {
                            // MitCad's own table: edited as the drawing's
                            // copy.
                            let Some(t) = find_table(drafting, name) else {
                                return Err(err(format!(
                                    "The drawing has no plot style table “{name}”."
                                )));
                            };
                            let tables = &mut drafting.tables_mut().plot_style_tables;
                            tables.push(t);
                            tables.len() - 1
                        }
                    };
                    let tables = &mut drafting.tables_mut().plot_style_tables;
                    tables[at].edit(edit).map_err(ApiError)?;
                    edited = full_table_json(&tables[at]);
                }
                // The sheet that plots with it (mitcad#5225).
                let mut settings = Value::Null;
                let mut warnings: Vec<String> = Vec::new();
                if let (Some(key), Some(name)) = (key, &taken) {
                    let mut s = settings_of(drafting, &key);
                    s.style_table = name.clone();
                    if let Some(t) = find_table(drafting, name) {
                        warnings.extend(mode_warning(drafting, &t));
                    }
                    settings = settings_json(&s);
                    drafting.tables_mut().plot_settings.insert(key, s);
                }
                Ok(json!({
                    "loaded": loaded_json,
                    "removed": removed,
                    "created": created_json,
                    "edited": edited,
                    "tables": tables_json(drafting),
                    "sheet": sheet,
                    "settings": settings,
                    "warnings": warnings,
                }))
            },
        )?
    } else {
        json!({"drawing": doc.find_drawing(drawing)?.uid})
    };
    if let (Some(path), Some(name)) = (&a.save, &target) {
        let found = doc.find_drawing(drawing)?;
        let table = match found.drafting.get() {
            Some(d) => find_table(d, name),
            None => PlotStyleTable::builtin(name),
        };
        let Some(table) = table else {
            return Err(err(format!(
                "The drawing has no plot style table “{name}”."
            )));
        };
        let ext = match table.kind {
            TableKind::Color => ".ctb",
            TableKind::Named => ".stb",
        };
        if !path.to_ascii_lowercase().ends_with(ext) {
            return Err(err(format!("“{}” is written as a {ext} file.", table.name)));
        }
        let bytes = write_table(&table).map_err(err)?;
        std::fs::write(path, bytes).map_err(|e| err(format!("cannot write {path}: {e}")))?;
        answer["saved"] = json!(path);
    }
    Ok(answer)
}

/// An object's own setting, or a value of its own.
fn or_object(value: Option<Value>) -> Value {
    value.unwrap_or_else(|| json!("object"))
}

/// A style with every property, as `edit` takes them.
fn style_json(s: &PlotStyle) -> Value {
    json!({
        "name": s.name,
        "description": s.description,
        "color": or_object(s.color.map(|[r, g, b]| json!(format!("#{r:02x}{g:02x}{b:02x}")))),
        "dither": s.dither,
        "grayscale": s.grayscale,
        "pen": s.pen,
        "virtual_pen": s.virtual_pen,
        "screening": s.screening,
        "linetype": or_object(s.linetype.map(|t| json!(t))),
        "adaptive": s.adaptive,
        "lineweight": or_object(s.lineweight.map(|w| json!(w))),
        "line_end": s.line_end,
        "line_join": s.line_join,
        "fill": s.fill,
    })
}

/// A table with every style's properties; a color-dependent table's styles
/// with their color too (`index_rgb`).
fn full_table_json(t: &PlotStyleTable) -> Value {
    json!({
        "name": t.name,
        "kind": kind_name(t.kind),
        "description": t.description,
        "styles": t
            .styles
            .iter()
            .enumerate()
            .map(|(at, s)| {
                let mut style = style_json(s);
                if t.kind == TableKind::Color
                    && let Ok(index) = u8::try_from(at + 1)
                {
                    // The color's swatch in the app's editor (mitcad#5328).
                    style["index_rgb"] = json!(color_hex(Color::Index(index)));
                }
                style
            })
            .collect::<Vec<_>>(),
    })
}

/// Runs `drafting_plot_setup`.
pub(crate) fn plot_setup<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingPlotSetupQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let indices: Vec<usize> = match query.sheet {
        Some(i) if i < drawing.sheets.len() => vec![i],
        Some(i) => return Err(err(format!("{} has no sheet {i}", drawing.name))),
        None => (0..drawing.sheets.len()).collect(),
    };
    let fresh;
    let drafting = match drawing.drafting.get() {
        Some(d) => d,
        None => {
            fresh = Drafting::new();
            &fresh
        }
    };
    let sheets: Vec<Value> = indices
        .iter()
        .map(|&si| {
            let sheet = &drawing.sheets[si];
            let settings = sheet
                .paper
                .as_deref()
                .map(|key| settings_of(drafting, key))
                .unwrap_or_default();
            let (w, h) = sheet.dimensions();
            let page = match plot_page(&settings, w, h) {
                Some(p) => json!({"width": p.width, "height": p.height, "scale": p.scale}),
                None => json!({"width": w, "height": h, "scale": 1.0}),
            };
            json!({"sheet": si, "settings": settings_json(&settings), "page": page})
        })
        .collect();
    let setups: Vec<Value> = page_setups(drafting).iter().map(page_setup_json).collect();
    // The drawing's named plot styles and the current one (mitcad#5225).
    let names: Vec<String> = style_names(drafting).into_iter().map(|(n, _)| n).collect();
    let mut answer = json!({
        "drawing": drawing.uid,
        "sheets": sheets,
        "page_setups": setups,
        "tables": tables_json(drafting),
        "color_dependent": color_dependent(&drafting.header),
        "plot_styles": names,
        "current_plot_style": style_ref_name(drafting, current_style(&drafting.header)),
    });
    if let Some(name) = &query.table {
        let Some(table) = find_table(drafting, name.trim()) else {
            return Err(err(format!(
                "The drawing has no plot style table “{}”.",
                name.trim()
            )));
        };
        answer["table"] = full_table_json(&table);
    }
    Ok(answer)
}

/// The plots of an export's sheets (`sheets[k]` is `indices[k]`'s): each
/// sheet's drafting as plotted with its settings, its model space
/// viewports' own groups emptied (the plot draws them, as the drafting
/// view does on screen); None for a drawing without drafting. The plots'
/// warnings are added to `warnings`.
pub(super) fn export_plots(
    drawing: &Drawing,
    indices: &[usize],
    sheets: &mut [SheetDrawn],
    warnings: &mut Vec<String>,
) -> Vec<Option<SheetPlot>> {
    if drawing.drafting.get().is_none() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(sheets.len());
    for (drawn, &si) in sheets.iter_mut().zip(indices) {
        let sheet = &mut drawn.composed.sheet;
        let plot = sheet_plot(drawing, si, sheet.width, sheet.height);
        if let Some(plot) = &plot {
            // The viewports' groups: drawn by the plot.
            let ids: Vec<&str> = plot
                .layers
                .iter()
                .filter_map(|l| l.view)
                .filter_map(|id| drawn.evaluated.index_of.get(&id))
                .map(|&i| drawn.evaluated.views[i].id.as_str())
                .collect();
            for group in sheet
                .groups
                .iter_mut()
                .filter(|g| g.id.as_deref().is_some_and(|id| ids.contains(&id)))
            {
                group.items.clear();
            }
            for w in &plot.warnings {
                if !warnings.contains(w) {
                    warnings.push(w.clone());
                }
            }
        }
        out.push(plot);
    }
    out
}
