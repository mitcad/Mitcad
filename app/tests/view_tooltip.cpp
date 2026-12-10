// SPDX-License-Identifier: MIT
// The tooltips of the 3D view (mitcad#4105, view/ViewToolTip.hpp): a tip
// stays while the pointer moves on the hovered item, closes once it leaves
// the item's area (or, without an area, moves off the pointer's own place),
// lets the pointer through to the view under it (also when it is shown
// again with other words), and an empty text hides it.
#include "UnitTests.hpp"
#include "view/ViewToolTip.hpp"

#include <QApplication>
#include <QElapsedTimer>
#include <QMouseEvent>
#include <QPointingDevice>
#include <QThread>
#include <QToolTip>
#include <QWidget>

#include <cstdio>

namespace {

// Qt hides a tip 300 ms after it is told to: past that, with the events
// handled meanwhile.
void settle(int ms = 450) {
  QElapsedTimer timer;
  timer.start();
  while (timer.elapsed() < ms) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    QThread::msleep(5);
  }
}

// The pointer moved to `at` over `view`, no button held.
void moveTo(QWidget& view, const QPoint& at) {
  const QPointF local(at);
  QMouseEvent move(QEvent::MouseMove, local, local, QPointF(view.mapToGlobal(at)), Qt::NoButton, Qt::NoButton,
                   Qt::NoModifier, QPointingDevice::primaryPointingDevice());
  QApplication::sendEvent(&view, &move);
}

} // namespace

int viewToolTipTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "view_tooltip: %s\n", message);
      ++failures;
    }
  };
  QWidget view;
  view.setMouseTracking(true);
  view.resize(240, 200);
  view.show();
  settle(50);

  // On an item: shown, lets the pointer through, kept while the pointer
  // stays on the item.
  const QRect item(40, 40, 30, 16);
  showViewToolTip(view.mapToGlobal(QPoint(50, 48)), QStringLiteral("d1 = 20 mm"), &view, item);
  check(QToolTip::isVisible() && QToolTip::text() == QStringLiteral("d1 = 20 mm"), "the item's tip is shown");
  check(shownToolTipPassesPointer(), "the item's tip lets the pointer through to the view");
  moveTo(view, QPoint(60, 50));
  settle();
  check(QToolTip::isVisible(), "a move on the item keeps its tip");

  // Shown again with other words: the reused tip still lets the pointer
  // through.
  showViewToolTip(view.mapToGlobal(QPoint(60, 50)), QStringLiteral("d1 = 25 mm"), &view, item);
  check(QToolTip::isVisible() && QToolTip::text() == QStringLiteral("d1 = 25 mm"), "the tip shows the new words");
  check(shownToolTipPassesPointer(), "the tip shown again lets the pointer through");

  // Off the item (as onto geometry under the tip): closed.
  moveTo(view, QPoint(60, 90));
  settle();
  check(!QToolTip::isVisible(), "leaving the item closes its tip");

  // No area: the pointer's own place.
  showViewToolTip(view.mapToGlobal(QPoint(120, 120)), QStringLiteral("Wall thickness 2 mm"), &view, QRect());
  check(QToolTip::isVisible(), "a face's tip is shown");
  check(shownToolTipPassesPointer(), "a face's tip lets the pointer through");
  moveTo(view, QPoint(121, 121));
  settle();
  check(QToolTip::isVisible(), "a pixel's move keeps a face's tip");
  moveTo(view, QPoint(120 + 2 * kViewToolTipPointerReach, 120));
  settle();
  check(!QToolTip::isVisible(), "a move off the pointer's place closes a face's tip");

  // An empty text hides the tip shown.
  showViewToolTip(view.mapToGlobal(QPoint(50, 48)), QStringLiteral("Center of Mass"), &view, item);
  check(QToolTip::isVisible(), "the marker's tip is shown");
  showViewToolTip(view.mapToGlobal(QPoint(50, 48)), QString(), &view, item);
  settle();
  check(!QToolTip::isVisible(), "an empty text hides the tip");
  check(!shownToolTipPassesPointer(), "no tip is shown to let the pointer through");
  return failures;
}

MITCAD_UNIT_TEST(viewToolTipTests);
