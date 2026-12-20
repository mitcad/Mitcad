// SPDX-License-Identifier: MIT
// A popup's text field and the system's input method (mitcad#5556, GitHub
// mitcad/Mitcad#1763, framework/PopupInputFocus.hpp): an open popup is
// activated, so that the input method follows its field, on Windows and X11
// while the application is the active one and the system lets it activate
// its windows; it is shown as Qt shows a popup where the system would
// refuse the activation (Windows session 0, mitcad#1477), while another
// application is active, on Wayland (the compositor gives the grabbing
// popup the keyboard) and on macOS (a popup does not become the key
// window).
#include "UnitTests.hpp"
#include "framework/PopupInputFocus.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "popup_input_focus.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::popupFocusWay;
using mitcad::PopupFocusWay;

void wayTests() {
  const QString windows = QStringLiteral("windows");
  const QString xcb = QStringLiteral("xcb");
  // The reported case: Windows, the application in front.
  CHECK(popupFocusWay(windows, true, true) == PopupFocusWay::Activate);
  CHECK(popupFocusWay(xcb, true, true) == PopupFocusWay::Activate);
  CHECK(popupFocusWay(QStringLiteral("offscreen"), true, true) == PopupFocusWay::Activate);
  // Session 0 (mitcad#1477): the system's foreground is not the
  // application's, the activation would be refused and close the popup.
  CHECK(popupFocusWay(windows, true, false) == PopupFocusWay::Grab);
  // Another application active: nothing is taken from it.
  CHECK(popupFocusWay(windows, false, true) == PopupFocusWay::Grab);
  CHECK(popupFocusWay(xcb, false, true) == PopupFocusWay::Grab);
  // Wayland and macOS keep Qt's way.
  CHECK(popupFocusWay(QStringLiteral("wayland"), true, true) == PopupFocusWay::Grab);
  CHECK(popupFocusWay(QStringLiteral("wayland-egl"), true, true) == PopupFocusWay::Grab);
  CHECK(popupFocusWay(QStringLiteral("cocoa"), true, true) == PopupFocusWay::Grab);
}

void systemTests() {
#ifndef Q_OS_WIN
  // Only Windows refuses the foreground to a process that is not in front.
  CHECK(mitcad::systemLetsActivate());
#endif
}

} // namespace

int popupInputFocusTests() {
  wayTests();
  systemTests();
  return failures;
}
MITCAD_UNIT_TEST(popupInputFocusTests);
