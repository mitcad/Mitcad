// SPDX-License-Identifier: MIT
// A held key's repeats (mitcad#4711, framework/HeldKeyWatch.hpp): a first
// press is no repeat; a release and a press at the same time, as the system
// repeats a held key and Qt leaves unmarked when the press comes late, make
// the press a repeat, its shortcut override event too; a press Qt marks as
// a repeat is one; a real release and a later press, another key's press at
// the release's time and synthesized events without a time are real
// presses.
#include "UnitTests.hpp"
#include "framework/HeldKeyWatch.hpp"

#include <cstdio>

#include <QEvent>
#include <QKeyEvent>
#include <QtGlobal>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "held_key_watch.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

using mitcad::HeldKeyWatch;

// One key event of R (or `key`) at `time`.
void send(HeldKeyWatch& watch, QEvent::Type type, quint64 time, bool autoRepeat = false, int key = Qt::Key_R) {
  QKeyEvent event(type, key, Qt::NoModifier, QString(), autoRepeat);
  event.setTimestamp(time);
  watch.note(event);
}

int heldKeyWatchTests() {
  failures = 0;
  HeldKeyWatch watch;
  // A first press.
  send(watch, QEvent::ShortcutOverride, 1000);
  CHECK(!watch.repeating());
  send(watch, QEvent::KeyPress, 1000);
  CHECK(!watch.repeating());
  // The system's first repeat: a release and a press at one time, unmarked.
  send(watch, QEvent::KeyRelease, 1660);
  send(watch, QEvent::ShortcutOverride, 1660);
  CHECK(watch.repeating());
  send(watch, QEvent::KeyPress, 1660);
  CHECK(watch.repeating());
  // A repeat Qt marks.
  send(watch, QEvent::KeyRelease, 1700, true);
  send(watch, QEvent::ShortcutOverride, 1700, true);
  CHECK(watch.repeating());
  // The key let go, pressed again later: a real press.
  send(watch, QEvent::KeyRelease, 2200);
  send(watch, QEvent::ShortcutOverride, 2450);
  CHECK(!watch.repeating());
  send(watch, QEvent::KeyPress, 2450);
  CHECK(!watch.repeating());
  // Another key pressed at the release's time.
  send(watch, QEvent::KeyRelease, 3000);
  send(watch, QEvent::ShortcutOverride, 3000, false, Qt::Key_C);
  CHECK(!watch.repeating());
  // Synthesized events without a time.
  send(watch, QEvent::KeyRelease, 0);
  send(watch, QEvent::ShortcutOverride, 0);
  CHECK(!watch.repeating());
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(heldKeyWatchTests);
