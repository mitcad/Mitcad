// SPDX-License-Identifier: MIT
#pragma once

// The window as macOS' accessibility clients read it (mitcad#7362, GitHub
// mitcad/Mitcad#2029; app/command-notes/macos-accessibility-clients.md).
// Nothing elsewhere.

#include <QString>
#include <QtGlobal>

namespace mitcad::mac {

// What readNativeAccessibility() read. `fault` says what was wrong, or "".
struct NativeAccessibilityRead {
  int elements = 0; // the native elements of the shown windows
  int views = 0;    // the shown lists, trees and tables
  int selected = 0; // the selected items they answered
  int earlier = 0;  // the elements of the read before, asked again
  int obsolete = 0; // those of them whose control or row is gone
  QString fault;
};

#ifdef Q_OS_MACOS
// Corrects the ownership fault of Qt's native accessibility elements that
// crashed MitCad while another program read a list's selected items
// (QTBUG-149612 and QTBUG-149629): an element that ends no longer deletes
// the interface of the list it belonged to, and an item without a place in
// its list has no row instead of an exception. Once, after the
// QApplication; every client keeps every element.
void guardAccessibilityElements();

// For the UI tests: reads the shown windows through their native elements
// in this process, no permission needed: first each list's selected items,
// compared with Qt's, then every element, and the elements of the read
// before, which may be gone by now. A list whose accessible interface did
// not outlive the read, or what came since the read before, is a fault.
NativeAccessibilityRead readNativeAccessibility();
#else
inline void guardAccessibilityElements() {}
#endif

} // namespace mitcad::mac
