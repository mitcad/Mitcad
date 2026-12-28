// SPDX-License-Identifier: MIT
#pragma once

namespace mitcad {

// When a joint drag asks for its next preview (MainWindow::queryDragPreview,
// mitcad#3048): one at a time, the moves that come meanwhile merged into the
// next one. While another job holds the model the preview waits for it to
// end (mitcad#7018): asking again only at the next mouse move left the
// component behind a pointer that rested.
class DragPreviewTurn {
public:
  // The pointer moved.
  void moved() { m_pending = true; }
  // Whether a preview is to be asked for now.
  bool asks() const { return m_pending && !m_querying; }
  bool querying() const { return m_querying; }
  // It was asked for; `started` false when another job holds the model.
  // True: the caller asks again once the model is idle (idle(), then
  // asks()), which it arranges once however often it was refused.
  bool waitsForModel(bool started) {
    if (started) {
      m_pending = false;
      m_querying = true;
      return false;
    }
    const bool first = !m_waiting;
    m_waiting = true;
    return first;
  }
  void idle() { m_waiting = false; }
  // The preview was answered, refused or given up.
  void answered() { m_querying = false; }

private:
  bool m_pending = false;  // a move not previewed yet
  bool m_querying = false; // a preview's query running in a job
  bool m_waiting = false;  // the model's idle point waited for
};

} // namespace mitcad
