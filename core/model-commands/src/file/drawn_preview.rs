// SPDX-License-Identifier: MIT
//! Saves of a program without a 3D view (mitcad#5009, the command line
//! tool): a design that has no preview gets one drawn by the model's own
//! software renderer ([`Document::render_preview`], mitcad#1486), so that
//! file managers show a thumbnail of a design such a program saved first.
//!
//! The picture is the bodies the design shows (light bulbs, hidden
//! occurrences), seen from the isometric view framed to them, with their
//! appearances and edges on the application's background, [`WIDTH`] x
//! [`HEIGHT`] pixels (at most 256 a side, as the application's Save writes
//! them), stored as the design's `preview` beside the statistics as
//! [`Document::save_file_previewed`] stores the 3D view's. A design that
//! has a preview keeps it: the application's picture shows the view the
//! user chose. A design with no body to draw, or whose picture cannot be
//! drawn, is saved as before, without one, and the save says why in its
//! warning.

#[allow(unused_imports)]
use crate::ops::*;
use std::path::Path;

use super::{DesignError, DesignPreview, FileFormat};
use crate::document::Document;
use crate::kernel::Kernel;
use crate::preview::{Format, RenderArgs, View};

/// The drawn preview's width and height in pixels: 256 at most a side,
/// as the application's, in the 3D view's usual proportions.
pub const WIDTH: u32 = 256;
pub const HEIGHT: u32 = 192;

/// What [`Document::save_file_drawing_preview`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewedSave {
    /// The text written, as [`Document::save_file`] returns it.
    pub text: String,
    /// Why the design was saved without a preview, when it was: no body to
    /// draw, or a picture that failed. None when it has one.
    pub warning: Option<String>,
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait FileDrawnPreviewCommands<K: Kernel> {
    /// The design's preview as a program without a 3D view draws it (see
    /// the module documentation): the bodies it shows from the isometric
    /// view, of the results computed so far. Nothing in the document
    /// changes. An error, in words, when there is no body to draw or the
    /// picture fails.
    fn draw_design_preview(&self) -> Result<DesignPreview, String>;

    /// [`Document::save_file`] for a program without a 3D view (the
    /// command line tool's saves, mitcad#5009): a design without a preview
    /// is computed and gets one drawn ([`Document::draw_design_preview`])
    /// before it is written; one with a preview keeps it. When none can be
    /// drawn the design is saved without one and
    /// [`PreviewedSave::warning`] says why. A save that fails keeps the
    /// document without a preview.
    fn save_file_drawing_preview(
        &mut self,
        path: &Path,
        format: FileFormat,
    ) -> Result<PreviewedSave, DesignError>;
}

impl<K: Kernel> FileDrawnPreviewCommands<K> for Document<K> {
    fn draw_design_preview(&self) -> Result<DesignPreview, String> {
        let args = RenderArgs {
            view: View::Named("iso".to_owned()),
            size: [WIDTH, HEIGHT],
            format: Format::Png,
            ..RenderArgs::default()
        };
        const NO_BODIES: &str = "the design shows no bodies to draw";
        let drawn = |e: crate::document::ModelError| format!("the picture could not be drawn: {e}");
        // Nothing shown: said before a picture of the empty origin is
        // drawn and encoded.
        if self
            .preview_camera(&args)
            .map_err(drawn)?
            .instances
            .is_empty()
        {
            return Err(NO_BODIES.to_owned());
        }
        let picture = self.render_preview(&args, None).map_err(drawn)?;
        if picture.bodies.is_empty() {
            return Err(NO_BODIES.to_owned());
        }
        DesignPreview::from_png(&picture.full.png)
            .map_err(|e| format!("the picture could not be stored: {e}"))
    }

    fn save_file_drawing_preview(
        &mut self,
        path: &Path,
        format: FileFormat,
    ) -> Result<PreviewedSave, DesignError> {
        if self.kept_design_preview().is_some() {
            let text = self.save_file(path, format)?;
            return Ok(PreviewedSave {
                text,
                warning: None,
            });
        }
        // The picture needs the bodies: a design read from a file has
        // computed nothing yet, one built or imported here reuses its
        // results.
        self.recompute();
        let (drawn, warning) = match self.draw_design_preview() {
            Ok(preview) => (Some(preview), None),
            Err(why) => (
                None,
                Some(format!("the design is saved without a preview: {why}")),
            ),
        };
        let drew = drawn.is_some();
        self.set_kept_design_preview(drawn);
        let text = self.save_file(path, format).inspect_err(|_| {
            if drew {
                self.set_kept_design_preview(None);
            }
        })?;
        Ok(PreviewedSave { text, warning })
    }
}
