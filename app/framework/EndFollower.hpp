// SPDX-License-Identifier: MIT
#pragma once

#include <QObject>

class QScrollBar;

namespace mitcad {

// Keeps the end of a scrolled list in view while the reader follows it
// (mitcad#2961, GitHub mitcad/Mitcad#946): the Chat panel's conversation as
// an AI reply arrives and grows. Whenever the scroll bar's range changes
// (the list laid out taller or shorter, the area resized) and the end is
// being followed, the bar goes to its new end. The reader scrolling back
// (any move away from the end) stops following and holds the place; coming
// back to within kNearEnd pixels of the end, or follow(), resumes it.
//
// It watches the range itself instead of checking the end when a row is
// added: a row's new height reaches the scroll bar only once the list and
// then the scroll area are laid out, after the row was added, so a check
// at that time sees the old end, and a move queued then can run before the
// range has grown.
class EndFollower : public QObject {
public:
  // How near the end (in pixels) still counts as at the end.
  static constexpr int kNearEnd = 8;

  // Follows the end of `bar` (its child; it follows from the start).
  explicit EndFollower(QScrollBar* bar);

  // Whether the end is followed.
  bool following() const { return m_following; }
  // Follows the end from now on and goes there (a message of the reader's
  // own, a conversation shown anew), wherever the reader was.
  void follow();

private:
  void moveToEnd();
  void moved(int value);

  QScrollBar* m_bar = nullptr;
  bool m_following = true;
  bool m_moving = false; // the follower itself moves the bar
  int m_last = 0;        // the bar's value last seen
};

} // namespace mitcad
