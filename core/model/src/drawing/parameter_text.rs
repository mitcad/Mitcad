// SPDX-License-Identifier: MIT
//! Parameters in a drawing's texts (mitcad#2483): `{param:Length}` in a
//! text note, a leader note, a text drawn on the sheet or in a view, and a
//! title block field stands for the value of the design's parameter
//! `Length`, filled in whenever the sheet is drawn
//! (`model-api/src/drawing_templates.rs`), so the sheet and its exports
//! follow Edit Parameters. The reference is kept in the text as written:
//! two drawings may refer to different parameters, a template saved from a
//! sheet carries its references, and one whose parameter the design lacks
//! shows the reference itself.
//!
//! In a title block field the reference is one more of the names in
//! braces ([`super::template_def::fill`]). In a note or a text the
//! references are filled in, and so are the other names in braces that
//! name a property of what it is about (mitcad#5049: `{Mass}`, `{Area}`,
//! `{Identity/Customer}`, [`fill_names`]) or a value of the sheet's
//! title block (mitcad#5145: `{Checked By}`, `{scale}`); a name that
//! names nothing stays as written. A parameter renamed takes its references along
//! ([`Drawing::rename_parameter`]), and so does one copied with the
//! drawing's component (`design_names.rs`, mitcad#6731).

use super::annotate_def::{AnnotationType, SketchItem};
use super::def::Drawing;

/// What starts a parameter's reference inside the braces.
pub const PARAMETER_PREFIX: &str = "param:";

/// A reference to the parameter `name`, as Insert Parameter writes it.
pub fn reference(name: &str) -> String {
    format!("{{{PARAMETER_PREFIX}{name}}}")
}

/// The parameter a name in braces refers to: `param:Length` (the prefix
/// in any case, spaces around the name left out) gives `Length`; none for
/// another name or an empty one.
pub fn referenced(key: &str) -> Option<&str> {
    let key = key.trim();
    let prefix = key.get(..PARAMETER_PREFIX.len())?;
    if !prefix.eq_ignore_ascii_case(PARAMETER_PREFIX) {
        return None;
    }
    let name = key[PARAMETER_PREFIX.len()..].trim();
    (!name.is_empty()).then_some(name)
}

/// A text with each reference `{param:Name}` replaced by `value(Name)`; a
/// reference whose value is none stays as written, and so do braces that
/// are not a reference and a brace that is not closed.
pub fn fill_references(text: &str, value: &mut dyn FnMut(&str) -> Option<String>) -> String {
    fill_names(text, &mut |name| match name {
        Named::Parameter(name) => value(name),
        Named::Property(_) => None,
    })
}

/// What a name in a text's braces names (mitcad#5049): a parameter
/// (`{param:Length}`: `Length`) or, any other name, a property of what
/// the text is about (`{Mass}`, `{Identity/Customer}`: the name as
/// written, spaces around it left out).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named<'a> {
    Parameter(&'a str),
    Property(&'a str),
}

/// A text with each name in braces replaced by `value` of what it names
/// ([`Named`]); a name whose value is none stays as written, and so do
/// empty braces and a brace that is not closed.
pub fn fill_names(text: &str, value: &mut dyn FnMut(Named<'_>) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let inside = after
            .find(['{', '}'])
            .filter(|end| after.as_bytes()[*end] == b'}')
            .map(|close| (close, &after[..close]));
        let named = inside.and_then(|(close, key)| {
            let named = match referenced(key) {
                Some(name) => Named::Parameter(name),
                // `{param:}` names nothing, as `{}` does.
                None if key.trim().is_empty() || is_parameter_prefix(key) => return None,
                None => Named::Property(key.trim()),
            };
            Some((close, named))
        });
        match named {
            Some((close, named)) => {
                match value(named) {
                    Some(v) => out.push_str(&v),
                    None => out.push_str(&rest[open..open + close + 2]),
                }
                rest = &after[close + 1..];
            }
            None => {
                // Names nothing: the brace as it is, and on from there.
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Whether a name in braces is a parameter's prefix without a name
/// (`param:`).
fn is_parameter_prefix(key: &str) -> bool {
    let key = key.trim();
    key.get(..PARAMETER_PREFIX.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(PARAMETER_PREFIX))
}

/// The parameters a text refers to, each once, in order.
pub fn references(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    fill_references(text, &mut |name| {
        if !out.iter().any(|n| n == name) {
            out.push(name.to_owned());
        }
        None
    });
    out
}

/// A text with its references to the parameter `old` made references to
/// `new` (each written as Insert Parameter writes it); none when it has
/// none.
pub fn rename_references(text: &str, old: &str, new: &str) -> Option<String> {
    map_references(text, &mut |name| (name == old).then(|| new.to_owned()))
}

/// A text with its references to the parameters that `new` gives a name for
/// made references to that name, all at once; none when it has none
/// (mitcad#6731: a copied drawing's texts).
pub fn map_references(text: &str, new: &mut dyn FnMut(&str) -> Option<String>) -> Option<String> {
    let mut found = false;
    let renamed = fill_references(text, &mut |name| {
        new(name).map(|new| {
            found = true;
            reference(&new)
        })
    });
    found.then_some(renamed)
}

impl Drawing {
    /// Each text that shows parameters, read: its notes, its texts and its
    /// sheets' title block fields, the ones [`Drawing::change_texts`]
    /// changes.
    pub(super) fn read_texts(&self, read: &mut dyn FnMut(&str)) {
        for sheet in &self.sheets {
            for note in &sheet.notes {
                read(&note.text);
            }
            let views_sketch = sheet.views.iter().flat_map(|v| v.sketch.iter());
            for item in sheet.legacy_sketch.iter().chain(views_sketch) {
                if let SketchItem::Text { text, .. } = item {
                    read(text);
                }
            }
            for annotation in sheet.views.iter().flat_map(|v| v.annotations.iter()) {
                if annotation.kind == AnnotationType::Note
                    && let Some(text) = &annotation.text
                {
                    read(text);
                }
            }
            // A parameter table's chosen parameters (mitcad#8220), each as
            // the reference a text would have.
            for name in sheet.parameter_tables.iter().flat_map(|t| &t.parameters) {
                read(&reference(name));
            }
            if let Some(template) = &sheet.template {
                for field in &template.title_block.fields {
                    read(&field.text);
                }
            }
        }
        // The texts drawn on its sheets, in their paper spaces
        // (mitcad#4734).
        for si in 0..self.sheets.len() {
            for item in self.sheet_sketch(si) {
                if let SketchItem::Text { text, .. } = &item {
                    read(text);
                }
            }
        }
    }

    /// Each text that shows parameters (its notes, its texts and its
    /// sheets' title block fields) made what `follow` gives for it, where it
    /// gives one; whether any changed. A sheet without such a text stays
    /// shared (mitcad#4828, [`Drawing::change_sheets`]).
    pub(super) fn change_texts(&mut self, follow: &mut dyn FnMut(&str) -> Option<String>) -> bool {
        let mut changed = self.change_sheets(|sheet| {
            let mut changed = false;
            let mut change = |text: &mut String| {
                if let Some(new) = follow(text) {
                    *text = new;
                    changed = true;
                }
            };
            for note in &mut sheet.notes {
                change(&mut note.text);
            }
            let views_sketch = sheet.views.iter_mut().flat_map(|v| v.sketch.iter_mut());
            for item in sheet.legacy_sketch.iter_mut().chain(views_sketch) {
                if let SketchItem::Text { text, .. } = item {
                    change(text);
                }
            }
            for annotation in sheet
                .views
                .iter_mut()
                .flat_map(|v| v.annotations.iter_mut())
            {
                if annotation.kind == AnnotationType::Note
                    && let Some(text) = annotation.text.as_mut()
                {
                    change(text);
                }
            }
            // A parameter table's chosen parameters (mitcad#8220): each is
            // followed as the reference a text would have.
            for table in &mut sheet.parameter_tables {
                for name in &mut table.parameters {
                    let mut text = reference(name);
                    change(&mut text);
                    let new = text
                        .strip_prefix('{')
                        .and_then(|t| t.strip_suffix('}'))
                        .and_then(referenced);
                    if let Some(new) = new {
                        *name = new.to_owned();
                    }
                }
            }
            if let Some(template) = sheet.template.as_mut() {
                for field in &mut template.title_block.fields {
                    change(&mut field.text);
                }
            }
            changed
        });
        // The texts drawn on its sheets, in their paper spaces
        // (mitcad#4734); a sheet without such a text stays shared.
        for si in 0..self.sheets.len() {
            let renamed: Vec<SketchItem> = self
                .sheet_sketch(si)
                .into_iter()
                .filter_map(|item| match item {
                    SketchItem::Text {
                        id,
                        text,
                        at,
                        height,
                        style,
                    } => follow(&text).map(|text| SketchItem::Text {
                        id,
                        text,
                        at,
                        height,
                        style,
                    }),
                    _ => None,
                })
                .collect();
            for item in &renamed {
                if self.replace_sheet_sketch(si, item).unwrap_or(false) {
                    changed = true;
                }
            }
        }
        changed
    }

    /// Its references to the parameter `old` made references to `new`, in
    /// its notes, its texts, its sheets' title block fields and its drawing
    /// sketches' dimensions (mitcad#6731); whether any changed. A sheet
    /// without such a reference stays shared.
    pub fn rename_parameter(&mut self, old: &str, new: &str) -> bool {
        let mut changed = self.change_texts(&mut |text| rename_references(text, old, new));
        changed |= self.rename_parameter_in_view_sketches(old, new);
        changed |= self.rename_parameter_in_cut_sheet(old, new);
        // Its drafting's dimensional constraints' expressions
        // (mitcad#4753).
        if self
            .drafting
            .get()
            .is_some_and(|d| !d.constraints.is_empty())
            && let Ok(drafting) = self.drafting_mut()
            && mitcad_drafting::constraint::rename_parameter(drafting, old, new)
        {
            changed = true;
        }
        changed
    }

    /// Whether a dimensional constraint of its drafting reads the design's
    /// parameter `name` (mitcad#6738); a name one of the drawing's own
    /// constraints has is not the design's parameter.
    pub fn constraint_reads_parameter(&self, name: &str) -> bool {
        self.drafting
            .get()
            .is_some_and(|d| mitcad_drafting::constraint::uses_parameter(d, name))
    }

    /// Whether a dimensional constraint of its drafting looks a value up in
    /// the design's table `table`, in its column `column` when given
    /// (mitcad#6720).
    pub fn reads_table(&self, table: &str, column: Option<&str>) -> bool {
        self.drafting
            .get()
            .is_some_and(|d| mitcad_drafting::constraint::looks_up(d, table, column))
    }

    /// Its dimensional constraints' lookups in the table `table` (`column`
    /// None) or in its column made lookups in `new` (mitcad#6720); whether
    /// any changed.
    pub fn rename_table(&mut self, table: &str, column: Option<&str>, new: &str) -> bool {
        self.reads_table(table, column)
            && self.drafting_mut().is_ok_and(|drafting| {
                mitcad_drafting::constraint::rename_table(drafting, table, column, new)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(name: &str) -> Option<String> {
        match name {
            "Length" => Some("120 mm".to_owned()),
            "Maker" => Some("ACME".to_owned()),
            _ => None,
        }
    }

    #[test]
    fn other_names_are_filled_in_as_properties_and_unknown_ones_kept() {
        let mut asked: Vec<String> = Vec::new();
        let mut fill = |text: &str| {
            fill_names(text, &mut |named| match named {
                Named::Parameter(name) => values(name),
                Named::Property(key) => {
                    asked.push(key.to_owned());
                    match key {
                        "Mass" => Some("1.250 kg".to_owned()),
                        "Identity/Customer" => Some("Initech".to_owned()),
                        _ => None,
                    }
                }
            })
        };
        assert_eq!(
            fill("Mass: {Mass}, L = {param:Length}"),
            "Mass: 1.250 kg, L = 120 mm"
        );
        assert_eq!(fill("{ Identity/Customer }"), "Initech");
        // A name that names nothing stays as written, and so do empty
        // braces, a parameter's prefix alone and a brace not closed.
        assert_eq!(
            fill("{title} {x} {param:Width}"),
            "{title} {x} {param:Width}"
        );
        assert_eq!(
            fill("{} { } {param:} open { brace"),
            "{} { } {param:} open { brace"
        );
        assert_eq!(fill("a {b {Mass}}"), "a {b 1.250 kg}");
        assert_eq!(fill("ÄÖ {Mass}ü"), "ÄÖ 1.250 kgü");
        assert_eq!(
            asked,
            ["Mass", "Identity/Customer", "title", "x", "Mass", "Mass"]
        );
        // The parameters' own filling is as it was: other names untouched.
        assert_eq!(
            fill_references("Mass: {Mass} {param:Maker}", &mut values),
            "Mass: {Mass} ACME"
        );
    }

    #[test]
    fn references_are_listed_once_and_renamed() {
        assert_eq!(
            references("{param:A} {title} {param: B} {param:A}"),
            vec!["A".to_owned(), "B".to_owned()]
        );
        assert!(references("{title} {Set/Key}").is_empty());
        assert_eq!(
            rename_references("{param:A} and { param:A }, {param:B}", "A", "C").as_deref(),
            Some("{param:C} and {param:C}, {param:B}")
        );
        // Several at once: names that swap do not follow each other.
        let mut swap = |name: &str| match name {
            "A" => Some("B".to_owned()),
            "B" => Some("A".to_owned()),
            _ => None,
        };
        assert_eq!(
            map_references("{param:A}, {param:B}, {param:C}", &mut swap).as_deref(),
            Some("{param:B}, {param:A}, {param:C}")
        );
        assert_eq!(map_references("{param:C} {A}", &mut swap), None);
        assert_eq!(rename_references("{param:B}", "A", "C"), None);
        assert_eq!(reference("Length"), "{param:Length}");
        assert_eq!(referenced("param:Length"), Some("Length"));
        assert_eq!(referenced("title"), None);
        assert_eq!(referenced("pa"), None);
    }
}
