// SPDX-License-Identifier: MIT
//! Drafting texts (mitcad#4744): text styles, fonts, formatting codes and
//! the layout of single-line and multiline texts, which the outlines
//! (picking), the renderer and the commands share.
//!
//! - [`fonts`]: what a style's font names, the widths texts are measured
//!   with (the sheets' font's, moved here from `mitcad-model-drawing`,
//!   and a shape font's from mitcad#4903's font library);
//! - [`codes`]: a multiline text's formatting codes and a single-line
//!   text's specials, parsed into paragraphs and spans;
//! - [`layout`]: runs on baselines and the box they take;
//! - [`style`]: the text style table's edits and a style as it is used;
//! - [`frame`]: a multiline text's line spacing style, background mask and
//!   columns (mitcad#5222);
//! - `paragraphs`: a multiline text's paragraphs laid out with their
//!   indents, tabs, lists, spacing and stacks, in its columns
//!   (mitcad#5222);
//! - [`rich`]: a multiline text as the in-place editor shows and gives it
//!   back (mitcad#5222).
//! - [`cache`]: a multiline text's layout kept, so that it is laid out
//!   once per change, not per view or pick (mitcad#5321).
//!
//! Annotative texts (mitcad#4901) keep their DXF data as the file has it
//! (`Common::attached`, the `AcadAnnotative` application data); their
//! scaling is that ticket's.

pub mod codes;
pub mod fonts;
pub mod frame;
pub mod layout;
mod paragraphs;
pub mod rich;
pub mod style;

#[cfg(test)]
mod face_tests;
#[cfg(test)]
mod rich_tests;
#[cfg(test)]
mod tests;

pub use codes::{
    Format, Paragraph, ParagraphAlign, ParagraphProps, Span, Stack, StackKind, TabKind, TabStop,
    parse_line, parse_mtext, plain_mtext,
};
pub use fonts::{
    FontKind, FontMetrics, ShapeMetrics, SheetFont, metrics_for, shape_metrics, sheet_metrics,
    style_shape_fonts,
};
pub use frame::{ColumnKind, Columns, MASK_OFFSET, Mask, SpacingStyle};
pub use layout::{Laid, Look, Run, lay_out_mtext, lay_out_text};
pub use style::{TextStyleEdit, TextStyleUse, free_text_style_name};

// A multiline text laid out once per change (mitcad#5321).
pub mod cache;
pub use cache::{laid_mtext, layouts_made};
