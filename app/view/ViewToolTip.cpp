// SPDX-License-Identifier: MIT
// The tooltips of the 3D view (mitcad#4105, ViewToolTip.hpp).
#include "ViewToolTip.hpp"

#include <QApplication>
#include <QPoint>
#include <QRect>
#include <QString>
#include <QToolTip>
#include <QWidget>
#include <QWindow>

namespace mitcad {

namespace {

// The window Qt shows a tooltip in (a QTipLabel, not public API): the
// visible top-level widget of the tooltip type.
QWidget* shownTipWindow() {
  const QList<QWidget*> windows = QApplication::topLevelWidgets();
  for (QWidget* window : windows) {
    if (window->isVisible() && window->windowType() == Qt::ToolTip && window->inherits("QTipLabel")) {
      return window;
    }
  }
  return nullptr;
}

} // namespace

void showViewToolTip(const QPoint& global, const QString& text, QWidget* view, const QRect& area) {
  if (text.isEmpty() || view == nullptr) {
    QToolTip::hideText();
    return;
  }
  QRect kept = area;
  if (kept.isEmpty()) {
    const QPoint at = view->mapFromGlobal(global);
    kept = QRect(at.x() - kViewToolTipPointerReach, at.y() - kViewToolTipPointerReach,
                 2 * kViewToolTipPointerReach + 1, 2 * kViewToolTipPointerReach + 1);
  }
  QToolTip::showText(global, text, view, kept);
  // The tip's window lets the pointer through: the platform gives a move,
  // a press and a release where the tip lies to the view under it (on
  // macOS the window ignores mouse events, on X11 its input area is empty,
  // on Windows it is transparent to hit tests). The press closes the tip
  // (Qt closes a tip on any press), and Qt closes it when the pointer
  // leaves `kept`. A tip shown again reuses the window, which keeps the
  // flag; a new tip window is set here once more.
  if (QWidget* tip = shownTipWindow()) {
    if (QWindow* window = tip->windowHandle(); window != nullptr) {
      if (!window->flags().testFlag(Qt::WindowTransparentForInput)) {
        window->setFlag(Qt::WindowTransparentForInput, true);
      }
    }
  }
}

bool shownToolTipPassesPointer() {
  QWidget* tip = shownTipWindow();
  if (tip == nullptr) {
    return false;
  }
  const QWindow* window = tip->windowHandle();
  return window != nullptr && window->flags().testFlag(Qt::WindowTransparentForInput);
}

} // namespace mitcad
