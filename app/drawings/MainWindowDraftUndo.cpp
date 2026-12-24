// SPDX-License-Identifier: MIT
// U, Undo and Redo typed on the drafting command line (mitcad#5228,
// app/COMMANDS.md "2D drafting: the command line's history, Undo and
// Redo typed"): the command line asks (its response's undo_request), the
// window's own Undo and Redo do it, each step as Ctrl+Z and Ctrl+Y do in
// the Drawing workspace. Undo with a number takes that many steps back,
// stopping where the stack has no more.
#include "../MainWindow.hpp"

#include <QDebug>

#include "../framework/InputTurn.hpp"
#include "DrawingWorkspace.hpp"

namespace mitcad {

void MainWindow::connectDraftUndo() {
  connect(m_drawingWorkspace, &drawings::DrawingWorkspace::draftUndoAsked, this, [this](int steps) {
    // After the command line's response: Undo refreshes the drawing.
    afterEventWhenReadable(*this, this, [this, steps] {
      qDebug().noquote() << QStringLiteral("Drafting undo typed: %1 step(s)").arg(steps);
      for (int i = 0; i < steps; ++i) {
        const int before = undoDepth();
        undo();
        if (undoDepth() >= before) {
          break; // nothing more to take back, or refused
        }
      }
    });
  });
  connect(m_drawingWorkspace, &drawings::DrawingWorkspace::draftRedoAsked, this, [this] {
    afterEventWhenReadable(*this, this, [this] {
      qDebug().noquote() << QStringLiteral("Drafting redo typed");
      redo();
    });
  });
}

} // namespace mitcad
