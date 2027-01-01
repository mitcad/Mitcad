// SPDX-License-Identifier: MIT
// Where the keyboard is while a job's progress dialog shows (mitcad#8091,
// GitHub mitcad/Mitcad#2138): with a window of MitCad active the dialog takes
// the input and gives it back as it closes. With none active the user types
// in another application (an agent's call runs meanwhile): the dialog then
// shows without the keyboard, and nothing of MitCad is activated after it,
// where the next letters would start commands.
#pragma once

#include <QPointer>
#include <QString>
#include <QWidget>

namespace mitcad {

class JobDialogFocus {
public:
  // Shows `dialog` (showDialog); without activating it when no window of
  // MitCad is active now. It is modal either way.
  void show(QWidget* dialog);

  // What the log's "Progress dialog shown: <label>" ends with: " (without
  // the keys)", or nothing.
  QString logNote() const;

  // The window that gets the input back from `dialog`: the one that had it as
  // the dialog showed, else the one the dialog blocks; null when none of
  // MitCad's had it, also when the system activated the dialog meanwhile.
  QWidget* back(const QWidget* dialog) const;

private:
  QPointer<QWidget> m_before;
  bool m_quiet = false;
};

} // namespace mitcad
