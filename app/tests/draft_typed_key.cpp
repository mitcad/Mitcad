// SPDX-License-Identifier: MIT
// Typed text over the model space's drawing area (mitcad#5739,
// drawings/DraftTypedKey.hpp): printable characters with no modifier but
// Shift or the keypad's are the drafting command line's before the window's
// shortcuts ("rec" is Rectangle, not Recent Commands' R); keys with Ctrl,
// Alt or Meta and keys without printable text stay the window's or the
// drawing area's own.
#include "UnitTests.hpp"
#include "drawings/DraftTypedKey.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "draft_typed_key.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(x) check((x), #x, __LINE__)

} // namespace

int draftTypedKeyTests() {
  using mitcad::drawings::isDraftTypedKey;
  // Command names and their aliases, coordinates, Space (the command
  // line's Enter): typed.
  CHECK(isDraftTypedKey(Qt::NoModifier, QStringLiteral("r")));
  CHECK(isDraftTypedKey(Qt::NoModifier, QStringLiteral("d")));
  CHECK(isDraftTypedKey(Qt::NoModifier, QStringLiteral("s")));
  CHECK(isDraftTypedKey(Qt::NoModifier, QStringLiteral("2")));
  CHECK(isDraftTypedKey(Qt::NoModifier, QStringLiteral(",")));
  CHECK(isDraftTypedKey(Qt::NoModifier, QStringLiteral(" ")));
  CHECK(isDraftTypedKey(Qt::ShiftModifier, QStringLiteral("R")));
  CHECK(isDraftTypedKey(Qt::ShiftModifier, QStringLiteral("@")));
  CHECK(isDraftTypedKey(Qt::KeypadModifier, QStringLiteral("5")));
  CHECK(isDraftTypedKey(Qt::ShiftModifier | Qt::KeypadModifier, QStringLiteral(".")));
  // A shortcut with a modifier (Ctrl+R, Ctrl+Z, Alt+letter, Meta+letter):
  // the window's.
  CHECK(!isDraftTypedKey(Qt::ControlModifier, QStringLiteral("r")));
  CHECK(!isDraftTypedKey(Qt::ControlModifier | Qt::ShiftModifier, QStringLiteral("Z")));
  CHECK(!isDraftTypedKey(Qt::AltModifier, QStringLiteral("e")));
  CHECK(!isDraftTypedKey(Qt::MetaModifier, QStringLiteral("r")));
  // No printable text (a function key, Home, Esc, Backspace, Delete, Tab,
  // Return): the drawing area's own handling or the window's.
  CHECK(!isDraftTypedKey(Qt::NoModifier, QString()));
  CHECK(!isDraftTypedKey(Qt::NoModifier, QStringLiteral("\x1b")));
  CHECK(!isDraftTypedKey(Qt::NoModifier, QStringLiteral("\b")));
  CHECK(!isDraftTypedKey(Qt::NoModifier, QStringLiteral("\x7f")));
  CHECK(!isDraftTypedKey(Qt::NoModifier, QStringLiteral("\t")));
  CHECK(!isDraftTypedKey(Qt::NoModifier, QStringLiteral("\r")));
  return failures;
}
MITCAD_UNIT_TEST(draftTypedKeyTests);
