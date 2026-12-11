// SPDX-License-Identifier: MIT
//! Texture sets fetched for library appearances (mitcad#4092): the
//! application fetches the CC0 set a library look names
//! ([`crate::appearance::online_texture`]) when the look is set, and
//! embeds it here (`embed_library_texture`). The design then shows the
//! look with that texture wherever it opens, offline too, and the file
//! keeps it (`library_textures`, `file/v2.rs`).
//!
//! Embedding is no undo step: the texture arrives in the background,
//! after the step that set the look, and is not something the user did.
//! It goes into every state undo, redo and an open command can bring back,
//! so an undo never takes it away again, and the design is modified
//! (unsaved) until it is saved.

use super::{DocState, Document, ModelError, invalid};
use crate::appearance::{self, Appearance, Texture};
use crate::kernel::Kernel;

impl<K: Kernel> Document<K> {
    /// The library appearances with a fetched texture set embedded, in the
    /// library's order: each the library's look with that texture.
    pub fn library_looks(&self) -> &[Appearance] {
        &self.state.library_looks
    }

    /// Embeds a texture set for the library appearance `id`, or with None
    /// takes the embedded one away (the library's own look again). Every
    /// image must be embedded: its `data`, or `"embedded": true` with the
    /// `image_sha256` of an image the design has already (shared, not
    /// copied). No undo step: see the module. Returns whether anything
    /// changed.
    pub fn embed_library_texture(
        &mut self,
        id: &str,
        texture: Option<Texture>,
    ) -> Result<bool, ModelError> {
        let library = appearance::library_appearance(id)
            .ok_or_else(|| invalid(format!("{id} is no library appearance")))?;
        let look = match texture {
            None => None,
            Some(texture) => Some(self.library_look(library, texture)?),
        };
        let kept = self.state.library_looks.iter().find(|a| a.id == id);
        if kept == look.as_ref() {
            return Ok(false);
        }
        let set = |state: &mut DocState| {
            state.library_looks.retain(|a| a.id != id);
            if let Some(look) = &look {
                state.library_looks.push(look.clone());
                state
                    .library_looks
                    .sort_by_key(|a| appearance::library().iter().position(|l| l.id == a.id));
            }
        };
        set(&mut self.state);
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            set(&mut step.state);
        }
        for checkpoint in [&mut self.command_checkpoint, &mut self.in_place_checkpoint]
            .into_iter()
            .flatten()
        {
            set(&mut checkpoint.state);
            for step in checkpoint.undo.iter_mut().chain(&mut checkpoint.redo) {
                set(&mut step.state);
            }
            // No state it can bring back is the saved file's any more.
            checkpoint.saved_revision = None;
        }
        if let Some(preview) = &mut self.preview {
            set(&mut preview.state);
        }
        // Not the saved file's: modified until saved, also after an undo
        // back to the state that was saved.
        self.saved_revision = None;
        self.state_changed();
        Ok(true)
    }

    /// The library's look with `texture`, its images checked and shared
    /// with those the design has.
    fn library_look(
        &self,
        library: &Appearance,
        mut texture: Texture,
    ) -> Result<Appearance, ModelError> {
        let mut images = appearance::embedded_images(
            self.state
                .appearances
                .iter()
                .chain(&self.state.library_looks),
        );
        for slot in texture.slots_mut() {
            let what = appearance::slot_name(slot.map);
            if slot.image.is_some() {
                return Err(invalid(format!(
                    "{what}: `image` is for design files only: send `data`, or `\"embedded\": true` \
                     with `image_sha256`"
                )));
            }
            let digest = slot.image_sha256.take();
            if std::mem::take(slot.embedded) && slot.data.is_none() {
                let digest = digest.ok_or_else(|| {
                    invalid(format!("{what}: `\"embedded\": true` needs `image_sha256`"))
                })?;
                *slot.data = Some(images.get(&digest).cloned().ok_or_else(|| {
                    invalid(format!(
                        "{what}: the design embeds no image with the SHA-256 {digest}"
                    ))
                })?);
            }
            if slot.data.is_none() {
                return Err(invalid(format!(
                    "{what}: a library appearance's texture is embedded in the design: \
                     send the image's `data`"
                )));
            }
        }
        appearance::share_images(&mut texture, &mut images);
        let look = Appearance {
            texture: Some(texture),
            ..library.clone()
        };
        look.check().map_err(invalid)?;
        Ok(look)
    }
}
