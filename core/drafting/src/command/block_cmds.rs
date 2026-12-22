// SPDX-License-Identifier: MIT
//! The block commands (mitcad#4747) on the command line: Block (define a
//! block from entities), Insert and Insert Array (a block reference, its
//! scale, turn, array and attribute values), Attribute Definition, Edit
//! Attributes, Edit Block (the block edited in place) and Close Block (its
//! changes saved or discarded). Each works through `crate::blocks`, so
//! that the command line and the JSON commands do the same. Explode, of
//! block references and polylines alike, is the modify commands' (its
//! parts through [`crate::Drafting::explode`]).
//!
//! Entities are selected as every command selects them (mitcad#4739: in
//! the view, or `W` and two corners typed at the prompt, then Enter); a
//! block reference by a point inside it.

use std::collections::BTreeMap;
use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use super::select::selected;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::blocks::import::{
    KEPT, SourceDrawing, drawing_named, import_block, insertable_blocks, insertable_named,
    names_block_file, read_block_file,
};
use crate::blocks::{
    ATTRIBUTE_CONSTANT, ATTRIBUTE_INVISIBLE, InsertSpec, Originals, attribute_defs, block_named,
    check_block_name, reference_at,
};
use crate::entity::{EntityKind, Text};
use crate::handle::Handle;
use crate::kinds::AttDef;
use crate::space::{Drafting, SpaceId};
use crate::xref::XrefFiles;

/// The height a new attribute definition offers when the current text
/// style has none, in the space's unit.
const DEFAULT_TEXT_HEIGHT: f64 = 2.5;

// --- Block -----------------------------------------------------------------------

/// The command `block`: a name, a base point, the entities, then what
/// becomes of them (Convert to a reference of the new block, Keep, Delete).
#[derive(Default)]
pub struct BlockCommand {
    name: Option<String>,
    base: Option<P2>,
    picked: Option<Vec<Handle>>,
}

pub fn make_block() -> Box<dyn Command> {
    Box::<BlockCommand>::default()
}

impl Command for BlockCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match (&self.name, self.base, &self.picked) {
            (None, ..) => Request::new(Ask::Text, "Block name"),
            (Some(_), None, _) => Request::new(Ask::Point, "Base point"),
            (Some(_), Some(_), None) => Request::new(Ask::Selection, "Select the block's entities"),
            (Some(_), Some(_), Some(_)) => Request::new(Ask::Choice, "The selected entities")
                .option("convert", "Convert")
                .option("keep", "Keep")
                .option("delete", "Delete")
                .default(Value::Option("convert".to_string())),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.name.is_none() {
            let Value::Text(name) = value else {
                return Err("Type the block's name.".to_string());
            };
            let name = name.trim().to_string();
            check_block_name(&cx.drafting.tables, &name, None)?;
            self.name = Some(name);
            return Ok(Step::Next);
        }
        let Some(base) = self.base else {
            let Value::Point(p) = value else {
                return Err("Give the base point.".to_string());
            };
            self.base = Some(p);
            return Ok(Step::Next);
        };
        if self.picked.is_none() {
            self.picked = Some(selected(value, cx.drafting, cx.space, |_| None)?);
            return Ok(Step::Next);
        }
        let picked = self.picked.clone().unwrap_or_default();
        let originals = match value {
            Value::Option(id) if id == "keep" => Originals::Keep,
            Value::Option(id) if id == "delete" => Originals::Delete,
            Value::Option(id) if id == "convert" => Originals::Convert,
            _ => return Err("Choose Convert, Keep or Delete.".to_string()),
        };
        let name = self.name.clone().unwrap_or_default();
        cx.drafting
            .define_block(cx.space, &name, base, &picked, originals)?;
        Ok(Step::Done)
    }
}

// --- Insert and Insert Array ------------------------------------------------------

/// The commands `insert` and `minsert`: a block by name, its insertion
/// point, scale and turn, for Insert Array its columns, rows and their
/// spacings, then a value for each of its attributes (Enter takes the
/// default).
///
/// At Block name a `.dxf`, `.dwg` or `.mitcad` file (mitcad#5810; a
/// relative path against the design's folder, where the caller lets the
/// command line read files) gives a block of that file instead: a
/// design's drawing is asked when more than one of them has blocks, then
/// the block's name in the file. The block is copied into the drawing
/// with what it needs when the reference is placed, merged by name
/// (`crate::blocks::import`), scaled from the file's unit to the space's;
/// a block whose name the drawing has is the drawing's own, and the note
/// says so.
#[derive(Default)]
pub struct InsertCommand {
    array: bool,
    files: Option<Arc<XrefFiles>>,
    /// The file a block is chosen from (mitcad#5810).
    file: Option<FileChoice>,
    /// Whether the drawing's own block of the file block's name was
    /// placed.
    kept: bool,
    block: Option<Handle>,
    at: Option<P2>,
    scale: Option<f64>,
    rotation: Option<f64>,
    columns: Option<u32>,
    rows: Option<u32>,
    column_spacing: Option<f64>,
    row_spacing: Option<f64>,
    values: Vec<String>,
}

pub fn make_insert() -> Box<dyn Command> {
    Box::<InsertCommand>::default()
}

pub fn make_insert_array() -> Box<dyn Command> {
    Box::new(InsertCommand {
        array: true,
        ..InsertCommand::default()
    })
}

/// A file Insert takes a block of (mitcad#5810): its drawings, the one
/// chosen and the block's name in it.
struct FileChoice {
    drawings: Vec<SourceDrawing>,
    /// The drawing chosen, an index into `drawings`.
    drawing: Option<usize>,
    /// The block chosen, by its name in the file.
    block: Option<String>,
}

impl FileChoice {
    /// The drawings holding blocks to insert, as indices.
    fn with_blocks(&self) -> Vec<usize> {
        (0..self.drawings.len())
            .filter(|i| !self.drawings[*i].blocks().is_empty())
            .collect()
    }

    /// The drawing the block is chosen in: the one chosen, or the only
    /// one with blocks.
    fn source(&self) -> Option<&Arc<Drafting>> {
        let index = match self.drawing {
            Some(i) => Some(i),
            None => match self.with_blocks().as_slice() {
                [only] => Some(*only),
                _ => None,
            },
        }?;
        self.drawings.get(index)?.drafting.as_ref()
    }

    /// Whether a drawing of the design is still to be chosen.
    fn needs_drawing(&self) -> bool {
        self.drawing.is_none() && self.with_blocks().len() > 1
    }
}

impl InsertCommand {
    /// The block's attribute definitions to ask a value of.
    fn defs(drafting: &Drafting, block: Handle) -> Vec<AttDef> {
        drafting
            .tables
            .blocks
            .get(block)
            .map(|b| attribute_defs(b).into_iter().cloned().collect())
            .unwrap_or_default()
    }

    /// The file's drawing and the block's name in it, once chosen.
    fn file_block(&self) -> Option<(Arc<Drafting>, String)> {
        let file = self.file.as_ref()?;
        Some((file.source()?.clone(), file.block.clone()?))
    }

    /// Whether the block is chosen: the drawing's, or a file's.
    fn chosen(&self) -> bool {
        self.block.is_some() || self.file_block().is_some()
    }

    /// The attribute definitions of the block chosen: of the drawing's
    /// block, or, for a file's, of the drawing's block of its name (which
    /// is placed) or else of the file's.
    fn chosen_defs(&self, drafting: &Drafting) -> Vec<AttDef> {
        if let Some(block) = self.block {
            return InsertCommand::defs(drafting, block);
        }
        let Some((source, name)) = self.file_block() else {
            return Vec::new();
        };
        let def = drafting
            .tables
            .blocks
            .by_name(&name)
            .or_else(|| insertable_named(&source, &name));
        def.map(|b| attribute_defs(b).into_iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Takes the text given at Block name, Drawing of the design or Block
    /// name in the file.
    fn take_block(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Value::Text(text) = value else {
            return Err("Type the block's name.".to_string());
        };
        let Some(file) = &mut self.file else {
            if let Some(block) = block_named(&cx.drafting.tables, &text) {
                self.block = Some(block);
                return Ok(Step::Next);
            }
            // A file whose blocks are chosen from next (mitcad#5810).
            if names_block_file(&text)
                && let Some(files) = self.files.as_deref()
            {
                let drawings = read_block_file(&files.file(&text), files.designs.as_ref())?;
                let choice = FileChoice {
                    drawings,
                    drawing: None,
                    block: None,
                };
                if choice.with_blocks().is_empty() {
                    return Err("The file has no blocks to insert.".to_string());
                }
                self.file = Some(choice);
                return Ok(Step::Next);
            }
            return Err("The drawing has no block of that name.".to_string());
        };
        if file.needs_drawing() {
            let with_blocks = file.with_blocks();
            let named = drawing_named(&file.drawings, &text)
                .and_then(|d| file.drawings.iter().position(|o| std::ptr::eq(o, d)))
                .filter(|i| with_blocks.contains(i))
                .ok_or_else(|| "The design has no drawing of that name with blocks.".to_string())?;
            file.drawing = Some(named);
            return Ok(Step::Next);
        }
        let source = file
            .source()
            .ok_or_else(|| "The file has no blocks to insert.".to_string())?;
        let def = insertable_named(source, &text)
            .ok_or_else(|| "The file has no block of that name.".to_string())?;
        file.block = Some(def.name.clone());
        Ok(Step::Next)
    }

    /// Whether the array's steps are all given (always for Insert).
    fn array_given(&self) -> bool {
        if !self.array {
            return true;
        }
        match (self.columns, self.rows) {
            (Some(c), Some(r)) => {
                (c <= 1 || self.column_spacing.is_some()) && (r <= 1 || self.row_spacing.is_some())
            }
            _ => false,
        }
    }

    /// Inserts the reference; a file's block copied into the drawing
    /// first (mitcad#5810), in the same step.
    fn insert(&mut self, cx: &mut Context<'_>, defs: &[AttDef]) -> Result<Step, String> {
        let Some(at) = self.at else {
            return Err("Give the block and its insertion point.".to_string());
        };
        let (block, unit) = match (self.block, self.file_block()) {
            (Some(block), _) => (block, 1.0),
            (None, Some((source, name))) => {
                let imported = import_block(cx.drafting, cx.space, &source, &name)?;
                self.kept = imported.kept;
                (imported.block, imported.scale)
            }
            (None, None) => return Err("Give the block and its insertion point.".to_string()),
        };
        let scale = self.scale.unwrap_or(1.0) * unit;
        let mut spec = InsertSpec::at(block, at);
        spec.scale = [scale, scale];
        spec.rotation = self.rotation.unwrap_or(0.0);
        spec.columns = self.columns.unwrap_or(1);
        spec.rows = self.rows.unwrap_or(1);
        spec.column_spacing = self.column_spacing.unwrap_or(0.0);
        spec.row_spacing = self.row_spacing.unwrap_or(0.0);
        spec.values = defs
            .iter()
            .zip(&self.values)
            .map(|(d, v)| (d.tag.clone(), v.clone()))
            .collect::<BTreeMap<_, _>>();
        let common = cx.drafting.new_common();
        cx.drafting.insert_block(cx.space, common, &spec)?;
        Ok(Step::Done)
    }
}

/// A count typed for an array: a whole number from 1.
fn count(value: Value) -> Result<u32, String> {
    match value {
        Value::Number(n) if n >= 1.0 && n.fract() == 0.0 && n <= f64::from(u32::MAX) => {
            Ok(n as u32)
        }
        Value::Number(_) => Err("Type a whole number from 1.".to_string()),
        _ => Err("Type a number.".to_string()),
    }
}

impl Command for InsertCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        if !self.chosen() {
            return match &self.file {
                None => Request::new(Ask::Text, "Block name"),
                Some(file) if file.needs_drawing() => {
                    Request::new(Ask::Text, "Drawing of the design")
                }
                Some(file) => {
                    // The file's only block is offered as the default.
                    let request = Request::new(Ask::Text, "Block name in the file");
                    let blocks = file
                        .source()
                        .map(|s| insertable_blocks(s))
                        .unwrap_or_default();
                    match blocks.as_slice() {
                        [only] => request.default(Value::Text(only.name.clone())),
                        _ => request,
                    }
                }
            };
        }
        let Some(at) = self.at else {
            return Request::new(Ask::Point, "Insertion point");
        };
        if self.scale.is_none() {
            return Request::new(Ask::Number, "Scale").default(Value::Number(1.0));
        }
        if self.rotation.is_none() {
            return Request::new(Ask::Angle, "Rotation")
                .default(Value::Angle(0.0))
                .base(Some(at));
        }
        if self.array {
            match (self.columns, self.rows) {
                (None, _) => {
                    return Request::new(Ask::Number, "Columns").default(Value::Number(1.0));
                }
                (Some(_), None) => {
                    return Request::new(Ask::Number, "Rows").default(Value::Number(1.0));
                }
                (Some(c), Some(_)) if c > 1 && self.column_spacing.is_none() => {
                    return Request::new(Ask::Distance, "Column spacing").base(Some(at));
                }
                (Some(_), Some(r)) if r > 1 && self.row_spacing.is_none() => {
                    return Request::new(Ask::Distance, "Row spacing").base(Some(at));
                }
                _ => {}
            }
        }
        let defs = self.chosen_defs(drafting);
        match defs.get(self.values.len()) {
            Some(d) => {
                let prompt = if d.prompt.trim().is_empty() {
                    d.tag.clone()
                } else {
                    d.prompt.clone()
                };
                let request = Request::new(Ask::Text, &prompt);
                if d.text.text.is_empty() {
                    request
                } else {
                    request.default(Value::Text(d.text.text.clone()))
                }
            }
            None => Request::new(Ask::Choice, "Insert"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if !self.chosen() {
            return self.take_block(value, cx);
        }
        if self.at.is_none() {
            let Value::Point(p) = value else {
                return Err("Give the insertion point.".to_string());
            };
            self.at = Some(p);
            return Ok(Step::Next);
        }
        if self.scale.is_none() {
            match value {
                Value::Number(s) if s.is_finite() && s != 0.0 => self.scale = Some(s),
                _ => return Err("The scale is a number other than 0.".to_string()),
            }
            return Ok(Step::Next);
        }
        if self.rotation.is_none() {
            let Value::Angle(a) = value else {
                return Err("Give the rotation.".to_string());
            };
            self.rotation = Some(a);
        } else if !self.array_given() {
            if self.columns.is_none() {
                self.columns = Some(count(value)?);
            } else if self.rows.is_none() {
                self.rows = Some(count(value)?);
            } else {
                let Value::Distance(d) = value else {
                    return Err("Give the spacing.".to_string());
                };
                if self.columns.is_some_and(|c| c > 1) && self.column_spacing.is_none() {
                    self.column_spacing = Some(d);
                } else {
                    self.row_spacing = Some(d);
                }
            }
        } else {
            let text = match value {
                Value::Text(t) => t,
                Value::Enter => String::new(),
                _ => return Err("Type the attribute's value.".to_string()),
            };
            self.values.push(text);
        }
        if !self.array_given() {
            return Ok(Step::Next);
        }
        let defs = self.chosen_defs(cx.drafting);
        if self.values.len() < defs.len() {
            return Ok(Step::Next);
        }
        self.insert(cx, &defs)
    }

    fn given_files(&mut self, files: Option<Arc<XrefFiles>>) {
        self.files = files;
    }

    /// A file's block whose name the drawing has: its own is placed.
    fn note(&self) -> Option<String> {
        self.kept.then(|| KEPT.to_string())
    }
}

// --- Attribute Definition --------------------------------------------------------

/// The command `attdef`: a tag (with the options Invisible and Constant),
/// the prompt a reference's value is asked with, the default value, where
/// it starts and its height.
#[derive(Default)]
pub struct AttDefCommand {
    modes: u8,
    tag: Option<String>,
    prompt: Option<String>,
    default: Option<String>,
    at: Option<P2>,
}

pub fn make_attdef() -> Box<dyn Command> {
    Box::<AttDefCommand>::default()
}

impl Command for AttDefCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.tag.is_none() {
            let invisible = if self.modes & ATTRIBUTE_INVISIBLE != 0 {
                ("visible", "Visible")
            } else {
                ("invisible", "Invisible")
            };
            let constant = if self.modes & ATTRIBUTE_CONSTANT != 0 {
                ("variable", "Variable")
            } else {
                ("constant", "Constant")
            };
            return Request::new(Ask::Text, "Attribute tag")
                .option(invisible.0, invisible.1)
                .option(constant.0, constant.1);
        }
        if self.prompt.is_none() && self.modes & ATTRIBUTE_CONSTANT == 0 {
            return Request::new(Ask::Text, "Prompt");
        }
        if self.default.is_none() {
            let prompt = if self.modes & ATTRIBUTE_CONSTANT != 0 {
                "Value"
            } else {
                "Default value"
            };
            return Request::new(Ask::Text, prompt);
        }
        let Some(at) = self.at else {
            return Request::new(Ask::Point, "Start point");
        };
        let style = drafting
            .tables
            .text_styles
            .get(drafting.tables.current_text_style)
            .map_or(0.0, |s| s.height);
        let height = if style > 0.0 {
            style
        } else {
            DEFAULT_TEXT_HEIGHT
        };
        Request::new(Ask::Distance, "Height")
            .default(Value::Distance(height))
            .base(Some(at))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let text = |value: Value| -> Result<String, String> {
            match value {
                Value::Text(t) => Ok(t),
                Value::Enter => Ok(String::new()),
                _ => Err("Type a text.".to_string()),
            }
        };
        if self.tag.is_none() {
            match value {
                Value::Option(id) if id == "invisible" || id == "visible" => {
                    self.modes ^= ATTRIBUTE_INVISIBLE;
                }
                Value::Option(id) if id == "constant" || id == "variable" => {
                    self.modes ^= ATTRIBUTE_CONSTANT;
                }
                Value::Text(t) if !t.trim().is_empty() && !t.trim().contains(' ') => {
                    self.tag = Some(t.trim().to_uppercase());
                }
                _ => return Err("An attribute's tag is one word.".to_string()),
            }
            return Ok(Step::Next);
        }
        if self.prompt.is_none() && self.modes & ATTRIBUTE_CONSTANT == 0 {
            self.prompt = Some(text(value)?);
            return Ok(Step::Next);
        }
        if self.default.is_none() {
            self.default = Some(text(value)?);
            return Ok(Step::Next);
        }
        let Some(at) = self.at else {
            let Value::Point(p) = value else {
                return Err("Give the start point.".to_string());
            };
            self.at = Some(p);
            return Ok(Step::Next);
        };
        let height = match value {
            Value::Distance(h) if h.is_finite() && h > 0.0 => h,
            _ => return Err("The height is a length above 0.".to_string()),
        };
        let attdef = AttDef {
            text: Text {
                at,
                align_at: None,
                height,
                text: self.default.clone().unwrap_or_default(),
                rotation: 0.0,
                width_factor: 1.0,
                oblique: 0.0,
                style: cx.drafting.tables.current_text_style,
                halign: 0,
                valign: 0,
                flags: 0,
            },
            tag: self.tag.clone().unwrap_or_default(),
            prompt: self.prompt.clone().unwrap_or_default(),
            modes: self.modes,
            field_length: 0,
            lock_position: false,
        };
        let common = cx.drafting.new_common();
        cx.drafting
            .add(cx.space, common, EntityKind::AttDef(Box::new(attdef)))
            .ok_or_else(|| "The drawing has no such space.".to_string())?;
        Ok(Step::Done)
    }
}

// --- Edit Attributes ---------------------------------------------------------------

/// The command `attribute_edit`: a block reference by a point inside it,
/// then a new value for each of its attributes (Enter keeps the value).
#[derive(Default)]
pub struct AttributeEditCommand {
    reference: Option<Handle>,
    values: Vec<String>,
}

pub fn make_attribute_edit() -> Box<dyn Command> {
    Box::<AttributeEditCommand>::default()
}

/// A reference's attributes as (tag, value, prompt), the prompt its
/// block's definition's.
fn attributes_of(drafting: &Drafting, space: &SpaceId, h: Handle) -> Vec<(String, String, String)> {
    let Some(e) = drafting.space(space).and_then(|s| s.get(h)) else {
        return Vec::new();
    };
    let EntityKind::Insert(insert) = &e.kind else {
        return Vec::new();
    };
    let defs = drafting
        .tables
        .blocks
        .get(insert.block)
        .map(attribute_defs)
        .unwrap_or_default();
    insert
        .attributes
        .iter()
        .map(|a| {
            let prompt = defs
                .iter()
                .find(|d| d.tag.eq_ignore_ascii_case(&a.tag))
                .map(|d| d.prompt.clone())
                .filter(|p| !p.trim().is_empty())
                .unwrap_or_else(|| a.tag.clone());
            (a.tag.clone(), a.text.clone(), prompt)
        })
        .collect()
}

impl Command for AttributeEditCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        let Some(h) = self.reference else {
            return Request::new(Ask::Point, "Select a block reference");
        };
        let attributes = attributes_of(drafting, space, h);
        match attributes.get(self.values.len()) {
            Some((_, value, prompt)) => {
                Request::new(Ask::Text, prompt).default(Value::Text(value.clone()))
            }
            None => Request::new(Ask::Choice, "Edit Attributes"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(h) = self.reference else {
            let Value::Point(p) = value else {
                return Err("Click a block reference.".to_string());
            };
            let store = cx
                .drafting
                .space(cx.space)
                .ok_or_else(|| "The drawing has no such space.".to_string())?;
            let h =
                reference_at(store, p).ok_or_else(|| "No block reference is there.".to_string())?;
            if attributes_of(cx.drafting, cx.space, h).is_empty() {
                return Err("The block reference has no attributes.".to_string());
            }
            self.reference = Some(h);
            return Ok(Step::Next);
        };
        let text = match value {
            Value::Text(t) => t,
            _ => return Err("Type the attribute's value.".to_string()),
        };
        self.values.push(text);
        let attributes = attributes_of(cx.drafting, cx.space, h);
        if self.values.len() < attributes.len() {
            return Ok(Step::Next);
        }
        let values: BTreeMap<String, String> = attributes
            .iter()
            .zip(&self.values)
            .map(|((tag, ..), v)| (tag.clone(), v.clone()))
            .collect();
        cx.drafting.set_attributes(cx.space, h, &values)?;
        Ok(Step::Done)
    }
}

// --- Edit Block and Close Block --------------------------------------------------

/// The command `block_edit`: a block reference by a point inside it (its
/// block opened where it shows it), or the option Name and a block's name
/// (opened at the block's own coordinates).
#[derive(Default)]
pub struct BlockEditCommand {
    by_name: bool,
}

pub fn make_block_edit() -> Box<dyn Command> {
    Box::<BlockEditCommand>::default()
}

impl Command for BlockEditCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.by_name {
            Request::new(Ask::Text, "Block name")
        } else {
            Request::new(Ask::Point, "Select a block reference").option("name", "Name")
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match value {
            Value::Option(id) if id == "name" && !self.by_name => {
                self.by_name = true;
                Ok(Step::Next)
            }
            Value::Text(name) if self.by_name => {
                let block = block_named(&cx.drafting.tables, &name)
                    .ok_or_else(|| "The drawing has no block of that name.".to_string())?;
                cx.drafting.open_block_edit(cx.space, None, Some(block))?;
                Ok(Step::Done)
            }
            Value::Point(p) if !self.by_name => {
                let store = cx
                    .drafting
                    .space(cx.space)
                    .ok_or_else(|| "The drawing has no such space.".to_string())?;
                let h = reference_at(store, p)
                    .ok_or_else(|| "No block reference is there.".to_string())?;
                cx.drafting.open_block_edit(cx.space, Some(h), None)?;
                Ok(Step::Done)
            }
            _ if self.by_name => Err("Type the block's name.".to_string()),
            _ => Err("Click a block reference, or choose Name.".to_string()),
        }
    }
}

/// The command `block_close`: the block edited in place saved (every
/// reference follows) or its changes discarded.
#[derive(Default)]
pub struct BlockCloseCommand;

pub fn make_block_close() -> Box<dyn Command> {
    Box::new(BlockCloseCommand)
}

impl Command for BlockCloseCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Choice, "The block's changes")
            .option("save", "Save")
            .option("discard", "Discard")
            .default(Value::Option("save".to_string()))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let save = match value {
            Value::Option(id) if id == "save" => true,
            Value::Option(id) if id == "discard" => false,
            _ => return Err("Choose Save or Discard.".to_string()),
        };
        cx.drafting.close_block_edit(save)?;
        Ok(Step::Done)
    }
}
