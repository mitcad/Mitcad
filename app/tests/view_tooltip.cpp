// SPDX-License-Identifier: MIT
// The tooltips of the 3D view (mitcad#4105, view/ViewToolTip.hpp): a tip
// stays while the pointer moves on the hovered item, closes once it leaves
// the item's area (or, without an area, moves off the pointer's own place),
// lets the pointer through to the view under it (also when it is shown
// again with other words, and when the system fades or rolls its tooltips
// in, mitcad#6350), and an empty text hides it.
#include "UnitTests.hpp"
#include "view/ViewToolTip.hpp"

#include <QApplication>
#include <QElapsedTimer>
#include <QMouseEvent>
#include <QPointingDevice>
#include <QThread>
#include <QToolTip>
#include <QWidget>
#include <QWindow>

#include <cstdio>
#include <memory>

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

// A tooltip window that shows and takes the pointer: Qt's tooltip or the
// picture it animates the tooltip in with, both of the tooltip type.
bool aTipTakesPointer() {
  const QList<QWidget*> windows = QApplication::topLevelWidgets();
  for (const QWidget* window : windows) {
    if (window->isVisible() && window->windowType() == Qt::ToolTip &&
        (window->windowHandle() == nullptr ||
         !window->windowHandle()->flags().testFlag(Qt::WindowTransparentForInput))) {
      return true;
    }
  }
  return false;
}

// The system's tooltip animation as the test needs it, as it was at the end.
class TooltipEffects {
public:
  TooltipEffects(bool fade, bool roll) {
    QApplication::setEffectEnabled(Qt::UI_General, true);
    // Off first: switching the fade on switches the roll on with it.
    QApplication::setEffectEnabled(Qt::UI_FadeTooltip, false);
    QApplication::setEffectEnabled(Qt::UI_AnimateTooltip, roll);
    if (fade) {
      QApplication::setEffectEnabled(Qt::UI_FadeTooltip, true);
    }
  }
  ~TooltipEffects() {
    QApplication::setEffectEnabled(Qt::UI_FadeTooltip, m_fade);
    QApplication::setEffectEnabled(Qt::UI_AnimateTooltip, m_roll);
    QApplication::setEffectEnabled(Qt::UI_General, m_general);
  }
  TooltipEffects(const TooltipEffects&) = delete;
  TooltipEffects& operator=(const TooltipEffects&) = delete;

private:
  // isEffectEnabled is false for every effect while UI_General is off.
  const bool m_general = QApplication::isEffectEnabled(Qt::UI_General);
  const bool m_fade = QApplication::isEffectEnabled(Qt::UI_FadeTooltip);
  const bool m_roll = QApplication::isEffectEnabled(Qt::UI_AnimateTooltip);
};

} // namespace

int viewToolTipTests() {
  using namespace mitcad;
  int failures = 0;
  const auto checkAt = [&failures](int line, bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "view_tooltip.cpp:%d: check failed: %s\n", line, message);
      ++failures;
    }
  };
#define check(condition, message) checkAt(__LINE__, condition, message)
  // Without an animation, whatever this system has.
  auto effects = std::make_unique<TooltipEffects>(false, false);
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

  // With the system's tooltip animation on, Qt shows a picture of the tip
  // first and the tip's own window up to 150 ms later: no window of either
  // takes the pointer at any time (mitcad#6350). Faded in, and rolled in as
  // Windows has it by default.
  for (const bool fade : {true, false}) {
    effects.reset(); // the system's own back before the next
    effects = std::make_unique<TooltipEffects>(fade, true);
    check(QApplication::isEffectEnabled(fade ? Qt::UI_FadeTooltip : Qt::UI_AnimateTooltip),
          "the tooltip animation is on");
    showViewToolTip(view.mapToGlobal(QPoint(50, 48)),
                    fade ? QStringLiteral("d2 = 20 mm") : QStringLiteral("d3 = 20 mm"), &view, item);
#ifndef Q_OS_MACOS
    // Rolled in, the tip's own window is never there at once: the check
    // below does see the animation.
    check(fade || !QToolTip::isVisible(), "a tip rolled in shows its picture first");
#endif
    bool taken = aTipTakesPointer();
    QElapsedTimer waited;
    waited.start();
    while (!QToolTip::isVisible() && waited.elapsed() < 5000) {
      QCoreApplication::processEvents(QEventLoop::AllEvents, 5);
      taken = taken || aTipTakesPointer();
    }
    check(QToolTip::isVisible(), "the tip shows after its animation");
    check(!taken && !aTipTakesPointer(), "neither the tip nor its picture takes the pointer");
    check(shownToolTipPassesPointer(), "the animated tip lets the pointer through to the view");
    moveTo(view, QPoint(60, 90));
    settle();
    check(!QToolTip::isVisible(), "leaving the item closes the animated tip");
  }
#undef check
  return failures;
}

MITCAD_UNIT_TEST(viewToolTipTests);
