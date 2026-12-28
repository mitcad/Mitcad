// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>

#include <QAbstractButton>
#include <QObject>

#include "TestSync.hpp"

namespace mitcad {

// Rows that are made again whenever what they show was read again, also in
// the middle of a click. The new rows would then take the place of the one
// under the pointer between its press and its release: the release comes to
// a row that was not pressed, and the click does nothing (the Start page's
// groups and cards, when a git project's background sync ended just then).
// So the rows stay while one is held down and are made again right after it
// is let go, the click done first.
//
//   void Rows::rebuild() {
//     if (m_held.putOff(anyRowDown())) {
//       return;
//     }
//     ...
//   }
//
// with each row given to watch(). A row whose press becomes a drag gets no
// release of its own: the drag's end calls letGo() (start::CardDrag).
class HeldRows {
public:
  // `rebuild` makes the rows again (it asks putOff itself); `owner` lives
  // as long as this.
  HeldRows(QObject* owner, std::function<void()> rebuild) : m_owner(owner), m_rebuild(std::move(rebuild)) {}
  HeldRows(const HeldRows&) = delete;
  HeldRows& operator=(const HeldRows&) = delete;

  // Whether the row is pressed and not let go yet. A hidden one gets no
  // release, and does not count.
  static bool down(const QAbstractButton* row) { return row != nullptr && row->isVisible() && row->isDown(); }

  // Asked first by the rebuild: true while a row is held, and the rebuild
  // is made later; false: it goes on now, and none is due any more.
  bool putOff(bool held) {
    m_due = held;
    return held;
  }

  // Whether a rebuild waits.
  bool due() const { return m_due; }

  // A row whose release (also a press given up: the pointer let go
  // elsewhere, Escape, the focus lost) makes the rebuild that waits.
  void watch(QAbstractButton* row) {
    QObject::connect(row, &QAbstractButton::released, m_owner, [this] { letGo(); });
  }

  // The press is over: the rebuild that waits is made, from the event loop:
  // `released` comes before `clicked`, and the click still reads the row.
  void letGo() {
    if (!m_due) {
      return;
    }
    TestSync::singleShot(0, m_owner, [this] {
      if (m_due) {
        m_rebuild();
      }
    });
  }

private:
  QObject* m_owner;
  std::function<void()> m_rebuild;
  bool m_due = false;
};

} // namespace mitcad
