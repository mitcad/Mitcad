// SPDX-License-Identifier: MIT
#pragma once

#include <QtGlobal>

class QLineEdit;

namespace mitcad {

// Sketch precision/dimension editors retain a hidden Qt value presenter,
// while the user edits a real NSTextField in an AppKit child panel. Geometry,
// text, selection, validity and destruction follow the presenter. Set its
// nativeInlineInvalid property to expose the shared validation state, and
// its nativeInlineLeavesHistory property while nothing is typed into it and
// Undo and Redo are the design's, not the text's (mitcad#7294).
#if defined(MITCAD_MAC_UI) && defined(MITCAD_MACOS_NATIVE_UI)
bool showNativeInlineEditor(QLineEdit* presenter);
bool focusNativeInlineEditor(QLineEdit* presenter);
bool nativeInlineEditorFocused(const QLineEdit* presenter);
void hideNativeInlineEditor(QLineEdit* presenter);
// Whether the editor with the keyboard, if any, leaves Undo and Redo to the
// design.
bool nativeInlineEditorLeavesHistory();
#else
inline bool showNativeInlineEditor(QLineEdit*) { return false; }
inline bool focusNativeInlineEditor(QLineEdit*) { return false; }
inline bool nativeInlineEditorFocused(const QLineEdit*) { return false; }
inline void hideNativeInlineEditor(QLineEdit*) {}
inline bool nativeInlineEditorLeavesHistory() { return false; }
#endif

} // namespace mitcad
