// SPDX-License-Identifier: MIT
//! The form of a sheets' PDF (mitcad#6963): the places its groups say are
//! filled in by hand ([`FormField`]) as the document's form fields
//! (AcroForm), each a widget over its cell on its page: text fields that
//! are empty and take what is typed in Helvetica at the table's letters'
//! height, and unsigned signature fields. What the page draws there (the
//! cell's lines) is drawn as in every other file. A document without such
//! places has no form at all.

use std::collections::HashSet;

use super::P2;
use super::pdf::{PT, n, pdf_text_string};
use super::plot::SheetPlot;
use super::sheet::{FieldKind, FormField, Sheet, font_size};

/// A widget is printed with its page.
const PRINT: u32 = 4;
/// A text field that takes more than one line.
const MULTILINE: u32 = 1 << 12;

/// A field placed on its page: its rectangle in points.
struct Placed {
    page: usize,
    name: String,
    kind: FieldKind,
    min: P2,
    max: P2,
    /// How far its page is turned counter-clockwise on its plot's paper,
    /// degrees: 0, 90, 180 or 270.
    turn: i32,
    /// Its letters' size, points.
    size: f64,
}

/// The fields of a document, in the order of its pages.
#[derive(Default)]
pub(crate) struct Form {
    fields: Vec<Placed>,
    /// The number of its first object.
    first: usize,
}

/// A name of the form: without the full stop that parts a field's name
/// from its parent's, and with a number after it when it is taken.
fn free_name(name: &str, taken: &mut HashSet<String>) -> String {
    let name = name.replace('.', " ");
    let name = name.trim();
    let free = std::iter::once(name.to_owned())
        .chain((2..).map(|k| format!("{name} ({k})")))
        .find(|candidate| !taken.contains(candidate))
        .expect("a free name");
    taken.insert(free.clone());
    free
}

impl Form {
    /// The fields of these sheets, each where its page shows it: on the
    /// paper of its plot when it has one, turned and scaled with the sheet.
    pub(crate) fn of(sheets: &[Sheet], plots: &[Option<SheetPlot>]) -> Self {
        let mut taken = HashSet::new();
        let mut fields = Vec::new();
        for (page, sheet) in sheets.iter().enumerate() {
            let [a, b, c, d, e, f] = plots
                .get(page)
                .and_then(Option::as_ref)
                .and_then(|p| p.page.as_ref())
                .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |p| p.transform);
            let at = |p: P2| {
                [
                    (a * p[0] + c * p[1] + e) * PT,
                    (b * p[0] + d * p[1] + f) * PT,
                ]
            };
            let quarter = (b.atan2(a).to_degrees() / 90.0).round() as i32;
            let scale = a.hypot(b);
            for field in sheet.groups.iter().flat_map(|g| &g.fields) {
                let FormField {
                    name,
                    kind,
                    min,
                    max,
                    height,
                } = field;
                let (p, q) = (at(*min), at(*max));
                fields.push(Placed {
                    page,
                    name: free_name(name, &mut taken),
                    kind: *kind,
                    min: [p[0].min(q[0]), p[1].min(q[1])],
                    max: [p[0].max(q[0]), p[1].max(q[1])],
                    turn: quarter.rem_euclid(4) * 90,
                    size: font_size(*height) * scale * PT,
                });
            }
        }
        Self { fields, first: 0 }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// Its objects numbered from `first` on: the fields, then the text
    /// fields' appearances.
    pub(crate) fn number_from(&mut self, first: usize) {
        self.first = first;
    }

    /// The document's form dictionary.
    pub(crate) fn dictionary(&self) -> String {
        let fields: Vec<String> = (0..self.fields.len())
            .map(|i| format!("{} 0 R", self.first + i))
            .collect();
        let signed = self.fields.iter().any(|f| f.kind == FieldKind::Signature);
        format!(
            "<< /Fields [{}] /DR << /Font << /Helv 3 0 R >> >> /DA (/Helv 0 Tf 0 g){} >>",
            fields.join(" "),
            // There are signature fields.
            if signed { " /SigFlags 1" } else { "" }
        )
    }

    /// The entry of a page's dictionary for its fields; nothing for a page
    /// without any.
    pub(crate) fn annotations(&self, page: usize) -> String {
        let own: Vec<String> = self
            .fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.page == page)
            .map(|(i, _)| format!("{} 0 R", self.first + i))
            .collect();
        if own.is_empty() {
            String::new()
        } else {
            format!(" /Annots [{}]", own.join(" "))
        }
    }

    /// Its objects, in the order of their numbers.
    pub(crate) fn objects(&self) -> Vec<Vec<u8>> {
        let mut fields = Vec::with_capacity(self.fields.len());
        let mut appearances = Vec::new();
        for f in &self.fields {
            let (w, h) = (f.max[0] - f.min[0], f.max[1] - f.min[1]);
            let name = pdf_text_string(&f.name);
            let mut object = b"<< /Type /Annot /Subtype /Widget /T ".to_vec();
            object.extend_from_slice(&name);
            object.extend_from_slice(b" /TU ");
            object.extend_from_slice(&name);
            // The page's object is 5, 7, 9, ….
            let mut rest = format!(
                " /Rect [{} {} {} {}] /F {PRINT} /P {} 0 R",
                n(f.min[0]),
                n(f.min[1]),
                n(f.max[0]),
                n(f.max[1]),
                5 + 2 * f.page
            );
            if f.turn != 0 {
                rest.push_str(&format!(" /MK << /R {} >>", f.turn));
            }
            match f.kind {
                FieldKind::Signature => rest.push_str(" /FT /Sig >>"),
                FieldKind::Text => {
                    // Across the way its text runs.
                    let tall = if f.turn % 180 == 0 { h } else { w };
                    let flags = if tall > 3.0 * f.size { MULTILINE } else { 0 };
                    let appearance = self.first + self.fields.len() + appearances.len();
                    rest.push_str(&format!(
                        " /FT /Tx /Ff {flags} /V () /DA (/Helv {} Tf 0 g) /AP << /N {appearance} 0 R >> >>",
                        n(f.size)
                    ));
                    // Empty until something is typed.
                    let stream = b"/Tx BMC\nEMC";
                    let mut appearance = format!(
                        "<< /Type /XObject /Subtype /Form /BBox [0 0 {} {}] /Resources << /Font << /Helv 3 0 R >> >> /Length {} >>\nstream\n",
                        n(w),
                        n(h),
                        stream.len()
                    )
                    .into_bytes();
                    appearance.extend_from_slice(stream);
                    appearance.extend_from_slice(b"\nendstream");
                    appearances.push(appearance);
                }
            }
            object.extend_from_slice(rest.as_bytes());
            fields.push(object);
        }
        fields.extend(appearances);
        fields
    }
}
