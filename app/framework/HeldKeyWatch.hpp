// SPDX-License-Identifier: MIT
#pragma once

#include <QObject>
#include <QtGlobal>

class QEvent;
class QKeyEvent;

namespace mitcad {

// Whether the key press being handled repeats a key held down
// (mitcad#4711: a held key bound to a tool family's cycle starts one
// variant). QAction::setAutoRepeat(false) drops the presses Qt marks as
// repeats, but on X11 Qt marks one only when the repeat's press is already
// queued as it handles the release before it, and a repeat that comes later
// arrives as a release and a press of their own. The system gives a
// repeat's release and press the same time, which no two real presses
// have: such a press counts as a repeat here, as does one Qt marks.
// Synthesized events without a time (0) are real presses. Installed as an
// event filter of the application; it sees the shortcut's override event
// and the key events before the shortcut runs. Plain Qt Gui: the unit test
// held_key_watch feeds it events.
class HeldKeyWatch : public QObject {
  Q_OBJECT

public:
  explicit HeldKeyWatch(QObject* parent = nullptr);

  // While the press being handled is a repeat (until the event loop goes
  // on).
  bool repeating() const { return m_repeating; }
  // A key press, its shortcut override event or a key release.
  void note(const QKeyEvent& event);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  int m_releasedKey = 0;
  quint64 m_releasedAt = 0;
  bool m_repeating = false;
  bool m_clearQueued = false;
};

} // namespace mitcad
