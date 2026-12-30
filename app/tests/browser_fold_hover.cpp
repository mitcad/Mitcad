// SPDX-License-Identifier: MIT
// The Browser's fold control under the pointer (mitcad#3257): the viewport
// painted with the pointer on the Bodies folder's name and on the added half
// step before its arrow. The pixels that differ are the control's: all of
// them inside its click area (the indentation step and a half before the
// row's cell, as high as the row), filling it but for its rounded corners
// and edges; with the pointer back on the name the first picture is back.
// In the Docked, the Floating Card and the Floating Rows layout, the folder
// scrolled into sight first: every row is open, and those above it can be
// more than the panel shows. The clicks and the logged area are
// tools/ui-browser-fold-test.sh's.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "framework/ChromeStyle.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QEvent>
#include <QImage>
#include <QMouseEvent>
#include <QPoint>
#include <QPointF>
#include <QRect>
#include <QString>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QTreeWidgetItemIterator>
#include <QWidget>
#include <QtGlobal>

namespace {

int failures = 0;

using namespace mitcad;

void fail(const char* layout, const char* what) {
  std::fprintf(stderr, "browser_fold_hover.cpp: %s: %s\n", layout, what);
  ++failures;
}

// The root (C0) with one body, Lid, in its Bodies folder.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  root.bodies << QStringLiteral("F1.b0");
  snapshot.components.append(root);
  DocumentSnapshot::Body lid;
  lid.uid = QStringLiteral("F1.b0");
  lid.name = QStringLiteral("Lid");
  lid.component = QStringLiteral("C0");
  lid.visible = true;
  snapshot.bodies.insert(lid.uid, lid);
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

// The row that has the row `name` under it.
QTreeWidgetItem* parentOf(QTreeWidget* tree, const QString& name) {
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    if ((*it)->text(0) == name) {
      return (*it)->parent();
    }
  }
  return nullptr;
}

// The viewport as painted with the pointer moved to `at`.
QImage paintedWithPointer(QTreeWidget* tree, const QPoint& at) {
  QWidget* view = tree->viewport();
  QMouseEvent move(QEvent::MouseMove, QPointF(at), QPointF(view->mapToGlobal(at)), Qt::NoButton, Qt::NoButton,
                   Qt::NoModifier);
  QCoreApplication::sendEvent(view, &move);
  QCoreApplication::processEvents();
  return view->grab().toImage().convertToFormat(QImage::Format_ARGB32);
}

// The box of the pixels in which two pictures differ, in the pictures'
// pixels; empty when they are equal.
QRect difference(const QImage& a, const QImage& b) {
  QRect box;
  for (int y = 0; y < a.height(); ++y) {
    for (int x = 0; x < a.width(); ++x) {
      if (a.pixel(x, y) != b.pixel(x, y)) {
        box |= QRect(x, y, 1, 1);
      }
    }
  }
  return box;
}

void foldHoverTests(ChromeStyle style, bool rows, const char* layout) {
  const int failuresBefore = failures;
  const ChromeStyle was = chromeStyle();
  setChromeStyle(style);
  {
    BrowserPanel panel;
    panel.resize(360, 480);
    panel.setRowsBackground(rows);
    panel.rebuild(design(), false);
    panel.show();
    QCoreApplication::processEvents();
    auto* tree = panel.findChild<QTreeWidget*>();
    if (tree != nullptr) {
      tree->expandAll();
      QCoreApplication::processEvents();
    }
    QTreeWidgetItem* folder = tree != nullptr ? parentOf(tree, QStringLiteral("Lid")) : nullptr;
    if (folder != nullptr) {
      // How far down the row is follows from the rows before it and from the
      // font's height: cut off at the viewport's edge, its control would be
      // painted in part only (mitcad#7619).
      tree->scrollToItem(folder);
      QCoreApplication::processEvents();
    }
    if (folder == nullptr) {
      fail(layout, "no folder row with the body under it");
    } else {
      // Scrolled into sight: the rows the Browser has above the folder grow
      // with its features, and a row cut by the panel's edge is painted in
      // part only (mitcad#7621).
      tree->scrollToItem(folder);
      QCoreApplication::processEvents();
      const QRect cell = tree->visualItemRect(folder);
      const int step = tree->indentation();
      const int width = step + step / 2;
      const QRect area(cell.left() - width, cell.top(), width, cell.height());
      const QPoint onName(cell.left() + cell.width() / 2, cell.center().y());
      const QPoint onHalfStep(area.left() + step / 4, cell.center().y());
      const QImage name = paintedWithPointer(tree, onName);
      const QImage control = paintedWithPointer(tree, onHalfStep);
      const QImage again = paintedWithPointer(tree, onName);
      if (!tree->viewport()->rect().contains(area) || step <= 0 || name.size() != control.size() ||
          name.size() != again.size()) {
        fail(layout, "the folder's row has no room for its control in the picture");
      } else if (!tree->viewport()->rect().contains(area)) {
        fail(layout, "the folder's row is not whole in sight");
      } else {
        const qreal ratio = name.devicePixelRatio();
        const QRect clicked(qRound(area.left() * ratio), qRound(area.top() * ratio), qRound(area.width() * ratio),
                            qRound(area.height() * ratio));
        const QRect painted = difference(name, control);
        const int edge = qRound(2 * ratio);
        if (painted.isEmpty()) {
          fail(layout, "nothing is painted with the pointer on the control");
        } else if (!clicked.contains(painted)) {
          fail(layout, "the control is painted outside its click area");
        } else if (painted.width() < clicked.width() - edge || painted.height() < clicked.height() - 2 * edge) {
          fail(layout, "the control is painted smaller than its click area");
        }
        if (failures > failuresBefore) {
          std::fprintf(stderr, "  painted %d,%d %d x %d, clicked %d,%d %d x %d\n", painted.left(), painted.top(),
                       painted.width(), painted.height(), clicked.left(), clicked.top(), clicked.width(),
                       clicked.height());
        }
        if (!difference(name, again).isEmpty()) {
          fail(layout, "the control stays painted with the pointer back on the name");
        }
      }
    }
  }
  setChromeStyle(was);
}

} // namespace

int browserFoldHoverTests() {
  foldHoverTests(ChromeStyle::Docked, false, "Docked");
  foldHoverTests(ChromeStyle::Floating, false, "Floating Card");
  foldHoverTests(ChromeStyle::Floating, true, "Floating Rows");
  return failures;
}

MITCAD_UNIT_TEST(browserFoldHoverTests);
