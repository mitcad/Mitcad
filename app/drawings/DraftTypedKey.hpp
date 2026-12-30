// SPDX-License-Identifier: MIT
#pragma once
// Whether a key pressed over the model space's drawing area, or over a sheet
// while a drafting command runs (mitcad#7747), is typed text for the
// drafting command line (mitcad#5739): a printable character
// (letters, digits, the comma of a coordinate, Space) with no modifier but
// Shift or the keypad's. Such a key is the command line's before any of the
// window's shortcuts, as a text field takes it: "rec" typed there starts
// Rectangle, never Recent Commands' R, and the D of "dli" never starts the
// sheet's Dimension. Keys with Ctrl, Alt or Meta (Undo, Copy, …), function
// keys, Esc, Delete, Backspace, Tab and Return are not typed text and stay
// as they were.

#include <QString>
#include <Qt>

namespace mitcad::drawings {

inline bool isDraftTypedKey(Qt::KeyboardModifiers modifiers, const QString& text) {
  modifiers.setFlag(Qt::ShiftModifier, false);
  modifiers.setFlag(Qt::KeypadModifier, false);
  if (modifiers != Qt::NoModifier || text.isEmpty()) {
    return false;
  }
  for (const QChar c : text) {
    if (!c.isPrint()) {
      return false;
    }
  }
  return true;
}

} // namespace mitcad::drawings
