// SPDX-License-Identifier: MIT
// A value field's text while the model computes (mitcad#6850): what the user
// typed or is about to type over is not changed under the keyboard by a
// value or a commit that waited for the model. Read by CommandPanel and
// CommandSession, and by the unit test value_field_text.
#pragma once

#include <functional>
#include <utility>

#include <QHash>
#include <QLineEdit>
#include <QString>

namespace mitcad {

// Shows the state's text in a field. A text selected whole stays so: the
// field was given the keyboard to be typed over (the value editor closed by
// Enter while a preview computed; its "25 mm" reaches the state, and the
// field that still showed "25", only after it), and typing after a plain
// setText went behind the new text ("25 mm8 mm").
inline void showFieldText(QLineEdit& edit, const QString& text) {
  if (edit.text() == text) {
    return;
  }
  const bool whole = edit.hasSelectedText() && edit.selectedText() == edit.text();
  edit.setText(text);
  if (whole) {
    edit.selectAll();
  } else if (!edit.hasFocus()) {
    // The start of a long expression in sight, not its end (mitcad#656:
    // "shaft_bore_clearance", not "aft_bore_clearance").
    edit.setCursorPosition(0);
  }
}

// A value's commit (Enter, the field left) that waits for the model is of
// the text typed before it. Once more is typed into the same input, that
// text has a commit of its own to come: the waiting one must not write the
// unit into a value half typed ("13" became "13 mm" under the keyboard, and
// the rest typed made it "13 mm mm").
class ValueCommits {
public:
  // Something was typed into the input (also while it waits for the model).
  void typed(const QString& key) { ++m_typed[key]; }

  // The commit of what is typed into the input by now, to be run later: it
  // does nothing if the input is typed into before it runs. Not to be run
  // after this object is gone.
  std::function<void()> ofTyped(const QString& key, std::function<void()> commit) const {
    return [this, key, count = m_typed.value(key), commit = std::move(commit)] {
      if (m_typed.value(key) == count) {
        commit();
      }
    };
  }

private:
  QHash<QString, quint64> m_typed; // how many times each input was typed into
};

} // namespace mitcad
