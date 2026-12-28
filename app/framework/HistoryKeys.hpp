// SPDX-License-Identifier: MIT
#pragma once

class QAction;
class QKeyEvent;
class QLineEdit;

namespace mitcad {

// The Undo and Redo keys over a sketch's value field (mitcad#7294,
// app/command-notes/undo-over-value-fields.md): a drawing tool gives its
// first field the keyboard by itself, and a line edit keeps Undo and Redo
// for its own text, so the design's Undo never ran in the middle of a
// drawing.
//
// Whether `field`, offered `key` (QEvent::ShortcutOverride), leaves it to
// the window: the key is one of `undo`'s or `redo`'s own (the commands'
// actions, with the keys of Keyboard Shortcuts, or a non-Latin layout's key
// at their place, KeyPosition.hpp), the command can run now, nothing is
// typed into the field (`typed`) and the field has no step of its own text
// for that key to take.
bool fieldLeavesHistoryKey(const QLineEdit& field, bool typed, const QKeyEvent& key, const QAction* undo,
                           const QAction* redo);

} // namespace mitcad
