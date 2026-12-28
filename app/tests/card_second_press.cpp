// SPDX-License-Identifier: MIT
// A double-click in the 3D view whose first click brought a card up under
// the pointer (mitcad#7652): the second press and its release go to the view,
// not to the card's text; a double-click that began on the card stays there.
// Plain widgets on Qt's offscreen platform.
#include "UnitTests.hpp"
#include "framework/CardSecondPress.hpp"
#include "framework/GlassCard.hpp"

#include <cstdio>
#include <vector>

#include <QCoreApplication>
#include <QEvent>
#include <QLabel>
#include <QMouseEvent>
#include <QPoint>
#include <QPointF>
#include <QPointingDevice>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "card_second_press.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// Keeps the mouse events it gets, where they came.
class Recorder : public QObject {
public:
  explicit Recorder(QWidget& of) { of.installEventFilter(this); }
  bool eventFilter(QObject*, QEvent* event) override {
    if (event->type() == QEvent::MouseButtonPress || event->type() == QEvent::MouseButtonDblClick ||
        event->type() == QEvent::MouseButtonRelease) {
      types.push_back(event->type());
      last = static_cast<QMouseEvent*>(event)->position();
    }
    return false;
  }
  std::vector<QEvent::Type> types;
  QPointF last;
};

void send(QWidget& to, QEvent::Type type, const QPoint& global) {
  const bool down = type != QEvent::MouseButtonRelease;
  QMouseEvent event(type, QPointF(to.mapFromGlobal(global)), QPointF(to.window()->mapFromGlobal(global)),
                    QPointF(global), Qt::LeftButton, down ? Qt::LeftButton : Qt::NoButton, Qt::NoModifier,
                    QPointingDevice::primaryPointingDevice());
  QCoreApplication::sendEvent(&to, &event);
}

} // namespace

int cardSecondPressTests() {
  using Types = std::vector<QEvent::Type>;
  QWidget window;
  window.resize(400, 300);
  QWidget view(&window);
  view.setGeometry(20, 10, 360, 280);
  GlassCard card(&window);
  auto* text = new QLabel(QStringLiteral("Diameter: 6 mm"));
  card.setContent(text);
  card.setGeometry(200, 150, 160, 100);
  card.hide();
  window.show();
  QCoreApplication::processEvents();
  const CardSecondPress passes(&view);
  Recorder onView(view);
  Recorder onText(*text);
  const QPoint at = window.mapToGlobal(QPoint(260, 200));

  // The first click in the view; the card comes up there; the second.
  send(view, QEvent::MouseButtonPress, at);
  send(view, QEvent::MouseButtonRelease, at);
  card.show();
  QCoreApplication::processEvents();
  send(*text, QEvent::MouseButtonDblClick, at);
  send(*text, QEvent::MouseButtonRelease, at);
  CHECK(onText.types.empty());
  CHECK((onView.types == Types{QEvent::MouseButtonPress, QEvent::MouseButtonRelease, QEvent::MouseButtonDblClick,
                               QEvent::MouseButtonRelease}));
  CHECK(onView.last == QPointF(240, 190));

  // One that began on the card is the card's.
  onView.types.clear();
  for (const QEvent::Type type : {QEvent::MouseButtonPress, QEvent::MouseButtonRelease, QEvent::MouseButtonDblClick,
                                  QEvent::MouseButtonRelease}) {
    send(*text, type, at);
  }
  CHECK(onView.types.empty());
  CHECK(onText.types.size() == 4);
  return failures;
}

MITCAD_UNIT_TEST(cardSecondPressTests);
