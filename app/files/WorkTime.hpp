// SPDX-License-Identifier: MIT
#pragma once

// How long a design has been open and worked on since it was opened or made
// (mitcad#6378): a count of milliseconds of a clock the caller reads, with
// no timer and no window, so that a test gives it the times it wants.
//
// Active time runs from one activity to the next. Two activities further
// apart than the idle time leave the span between them out: the design was
// idle, and nothing of the wait is counted. In a background window or tab
// (pause) only the open time goes on.

#include <algorithm>

#include <QtGlobal>

namespace mitcad {

// A session's times in seconds, as Design Properties shows them.
struct DesignTimes {
  qint64 openSeconds = 0;
  qint64 activeSeconds = 0;
};

class WorkTime {
public:
  // The idle time, "Idle after" in Preferences.
  void setIdleAfter(qint64 milliseconds) { m_idleAfter = std::max<qint64>(milliseconds, 1); }

  // A design opened or made: both times from 0. `active`: in the active
  // window, where opening it is the first activity.
  void begin(qint64 now, bool active) {
    m_open = true;
    m_opened = now;
    m_active = 0;
    m_counting = active;
    m_last = now;
  }
  // No design is open (the Start page): both times 0.
  void end() {
    m_open = false;
    m_active = 0;
    m_counting = false;
  }
  bool isOpen() const { return m_open; }

  void activity(qint64 now) {
    if (!m_open) {
      return;
    }
    m_active += waiting(now);
    m_counting = true;
    m_last = now;
  }
  // The window or tab gives way to another design's: counted up to now, or
  // to the last activity when the design is idle.
  void pause(qint64 now) {
    m_active += waiting(now);
    m_counting = false;
  }

  qint64 openTime(qint64 now) const { return m_open ? std::max<qint64>(now - m_opened, 0) : 0; }
  // Up to the last activity: what no idle time takes back later (Save).
  qint64 settledActiveTime() const { return m_active; }
  // Up to now, while the design is not idle.
  qint64 activeTime(qint64 now) const { return m_active + waiting(now); }
  bool isIdle(qint64 now) const { return !m_counting || now - m_last >= m_idleAfter; }

private:
  // The time since the last activity, 0 once the design is idle.
  qint64 waiting(qint64 now) const {
    return m_open && !isIdle(now) ? std::max<qint64>(now - m_last, 0) : 0;
  }

  qint64 m_idleAfter = 10 * 60 * 1000;
  qint64 m_opened = 0;
  qint64 m_active = 0;
  qint64 m_last = 0;
  bool m_open = false;
  bool m_counting = false;
};

} // namespace mitcad
