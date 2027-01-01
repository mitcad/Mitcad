// SPDX-License-Identifier: MIT
// The Copy and Paste keys of components, bodies and sketches (mitcad#6585;
// app/COMMANDS.md "The Copy and Paste keys of components and bodies"): the
// system's keys (Ctrl+C and Ctrl+V, Cmd+C and Cmd+V on macOS) run the
// context menus' Copy on the selection and Paste into the active component,
// from the 3D view (MainWindow::keyPressEvent) and from the Browser's rows
// (BrowserPanel::setClipboardKeys). They come here only when nothing nearer
// takes them: a text field, an open sketch's own Copy and Paste, a CAM row,
// a drawing sheet and a list or table with keys of its own do.
#include "MainWindow.hpp"

#include <QAbstractItemView>
#include <QApplication>
#include <QtLogging>

#include "browser/BrowserController.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/TimelineWidget.hpp"

namespace mitcad {

bool MainWindow::takesClipboardKeys() {
  // Model mode with the design in sight: not while a command or a sketch is
  // open, a drawing or the Start page is over the view, or the design is
  // lent to Edit in Place.
  if (m_controller == nullptr || m_inPlaceBorrower || m_mode != Mode::Idle || startPageShown() || drawingOpen() ||
      viewPlace() != ViewPlace::Shown) {
    return false;
  }
  // A list or table other than the Browser's and the timeline's (Build's
  // parts, a report's rows): its keys are not the design's.
  for (const QWidget* focus = QApplication::focusWidget(); focus != nullptr; focus = focus->parentWidget()) {
    if (qobject_cast<const QAbstractItemView*>(focus) != nullptr &&
        !m_controller->browser()->isAncestorOf(focus) && !m_controller->timeline()->isAncestorOf(focus)) {
      return false;
    }
  }
  return true;
}

bool MainWindow::clipboardKey(bool paste, bool autoRepeat) {
  if (!takesClipboardKeys()) {
    return false;
  }
  if (!paste) {
    const bool items = BrowserController::offersCopy(m_selection);
    const QString sketch = items ? QString() : m_controller->sketchToCopy(m_selection);
    if (!items && sketch.isEmpty()) {
      return false;
    }
    if (!autoRepeat) {
      // Once no job reads or changes the model, as a menu's entry waits;
      // what was selected when the key was pressed.
      whenIdle(this, [this, items, sketch, selection = m_selection] {
        if (items) {
          m_controller->copyItems(selection);
        } else {
          m_controller->copySketch(sketch);
        }
      });
    }
    return true;
  }
  if (windowReadOnly()) {
    // The menus have no Paste in a read-only window either.
    if (!autoRepeat) {
      qDebug().noquote() << QStringLiteral("Paste key: nothing pasted, the window is read-only");
    }
    return true;
  }
  if (!autoRepeat) {
    // Asked again then: a Copy before it may have waited too, and another
    // command may have started.
    whenIdle(this, [this] {
      if (takesClipboardKeys() && !windowReadOnly() && m_controller->offersPaste()) {
        m_controller->pasteHere();
      }
    });
  }
  return true;
}

} // namespace mitcad
