// SPDX-License-Identifier: MIT
// The paint watch's window checks (mitcad#4349, GitHub mitcad/Mitcad#1454,
// framework/PaintWatch.hpp): Qt's rule for a widget that paints all of
// itself opaque; the opaque widgets that cover all of a window, which a
// repaint of the whole window on native Wayland left blank over the 3D
// view (the Start page in the Floating layout), and a page that paints
// itself without declaring it, which covers nothing; and a round of its own
// for the window's own request for a frame (what the title bar's buttons
// ask for on hover there): it forces no paint, logs what Qt painted, once
// per set of widgets shown, and names the covering widgets in the result.
// Qt Widgets on the offscreen platform.
#include "UnitTests.hpp"
#include "framework/PaintWatch.hpp"

#include <algorithm>
#include <cstdio>
#include <functional>
#include <vector>

#include <QApplication>
#include <QBrush>
#include <QColor>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QGraphicsOpacityEffect>
#include <QPalette>
#include <QRect>
#include <QRegion>
#include <QString>
#include <QStringList>
#include <QWidget>
#include <QWindow>
#include <QtLogging>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "paint_watch.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::PaintWatch;

bool waitFor(const std::function<bool()>& done, int milliseconds) {
  QElapsedTimer clock;
  clock.start();
  while (!done() && clock.elapsed() < milliseconds) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
  }
  return done();
}

QStringList names(const std::vector<const QWidget*>& widgets) {
  QStringList result;
  for (const QWidget* widget : widgets) {
    result << widget->objectName();
  }
  return result;
}

QWidget* child(QWidget* parent, const QString& name, const QRect& place) {
  auto* widget = new QWidget(parent);
  widget->setObjectName(name);
  widget->setGeometry(place);
  return widget;
}

void opaqueRuleTests() {
  QWidget window;
  QWidget* plain = child(&window, QStringLiteral("plain"), QRect(0, 0, 10, 10));
  CHECK(!PaintWatch::paintsOpaque(plain));
  CHECK(!PaintWatch::paintsOpaque(nullptr));

  QWidget* declared = child(&window, QStringLiteral("declared"), QRect(0, 0, 10, 10));
  declared->setAttribute(Qt::WA_OpaquePaintEvent);
  CHECK(PaintWatch::paintsOpaque(declared));
  // A graphics effect draws it through the effect: never opaque.
  declared->setGraphicsEffect(new QGraphicsOpacityEffect);
  CHECK(!PaintWatch::paintsOpaque(declared));

  // An auto-filled background counts with an opaque brush only.
  QWidget* filled = child(&window, QStringLiteral("filled"), QRect(0, 0, 10, 10));
  QPalette palette = filled->palette();
  palette.setColor(filled->backgroundRole(), QColor(40, 40, 40));
  filled->setPalette(palette);
  filled->setAutoFillBackground(true);
  CHECK(PaintWatch::paintsOpaque(filled));
  palette.setBrush(filled->backgroundRole(), QBrush(QColor(40, 40, 40, 128)));
  filled->setPalette(palette);
  CHECK(!PaintWatch::paintsOpaque(filled));
  palette.setBrush(filled->backgroundRole(), QBrush(Qt::NoBrush));
  filled->setPalette(palette);
  CHECK(!PaintWatch::paintsOpaque(filled));

  // A window paints its Window brush, unless told not to.
  QPalette windowPalette = window.palette();
  windowPalette.setColor(QPalette::Window, QColor(50, 50, 50));
  window.setPalette(windowPalette);
  CHECK(PaintWatch::paintsOpaque(&window));
  window.setAttribute(Qt::WA_NoSystemBackground);
  CHECK(!PaintWatch::paintsOpaque(&window));
}

void coverTests() {
  QWidget window;
  window.setObjectName(QStringLiteral("window"));
  window.resize(200, 100);
  // The Floating layout's shape: a holder with the view (here a plain
  // widget) over all of the window, the title row over the view, and the
  // Start page in the view over all of it.
  QWidget* holder = child(&window, QStringLiteral("holder"), QRect(0, 0, 200, 100));
  QWidget* view = child(holder, QStringLiteral("view"), QRect(0, 0, 200, 100));
  QWidget* titleRow = child(holder, QStringLiteral("titleRow"), QRect(0, 0, 200, 12));
  QWidget* page = child(view, QStringLiteral("startPage"), QRect(0, 0, 200, 100));
  window.show();
  CHECK(waitFor([&window] { return window.isVisible(); }, 2000));

  // The page as it is now: it paints all of itself without declaring it,
  // so nothing covers the window and a repaint of the window paints it.
  CHECK(PaintWatch::opaqueCover(&window).empty());
  CHECK(PaintWatch::opaqueChildren(&window).isEmpty());

  // Declared opaque, as before mitcad#4349: it covers all of the window.
  page->setAttribute(Qt::WA_OpaquePaintEvent);
  CHECK(names(PaintWatch::opaqueCover(&window)) == QStringList{QStringLiteral("startPage")});
  CHECK(PaintWatch::opaqueChildren(&window) == QRegion(window.rect()));
  // Seen from the view, the same page covers all of it.
  CHECK(PaintWatch::opaqueChildren(view) == QRegion(view->rect()));
  // An opaque title row over it is one more covering widget, outermost
  // ones only (not the page's own children).
  titleRow->setAutoFillBackground(true);
  QWidget* card = child(page, QStringLiteral("card"), QRect(10, 20, 30, 30));
  card->setAttribute(Qt::WA_OpaquePaintEvent);
  card->show();
  QStringList covering = names(PaintWatch::opaqueCover(&window));
  std::sort(covering.begin(), covering.end());
  CHECK((covering == QStringList{QStringLiteral("startPage"), QStringLiteral("titleRow")}));
  titleRow->setAutoFillBackground(false);
  card->hide();

  // Hidden, it covers nothing.
  page->hide();
  CHECK(PaintWatch::opaqueCover(&window).empty());
  page->show();
  CHECK(!PaintWatch::opaqueCover(&window).empty());

  // Masked to its upper half, the lower half is not covered.
  page->setMask(QRegion(0, 0, 200, 50));
  CHECK(PaintWatch::opaqueCover(&window).empty());
  CHECK(PaintWatch::opaqueChildren(&window) == QRegion(0, 0, 200, 50));
  page->clearMask();

  // Two opaque halves cover it together; one leaves the rest open.
  page->setAttribute(Qt::WA_OpaquePaintEvent, false);
  QWidget* left = child(view, QStringLiteral("left"), QRect(0, 0, 100, 100));
  QWidget* right = child(view, QStringLiteral("right"), QRect(100, 0, 100, 100));
  left->setAttribute(Qt::WA_OpaquePaintEvent);
  right->setAttribute(Qt::WA_OpaquePaintEvent);
  left->show();
  right->show();
  covering = names(PaintWatch::opaqueCover(&window));
  std::sort(covering.begin(), covering.end());
  CHECK((covering == QStringList{QStringLiteral("left"), QStringLiteral("right")}));
  right->hide();
  CHECK(PaintWatch::opaqueCover(&window).empty());
  CHECK(PaintWatch::opaqueChildren(&window) == QRegion(0, 0, 100, 100));
  CHECK(PaintWatch::opaqueCover(nullptr).empty());
}

// The "Paint check" lines logged meanwhile.
QStringList& paintChecks() {
  static QStringList lines;
  return lines;
}

QtMessageHandler& previousHandler() {
  static QtMessageHandler handler = nullptr;
  return handler;
}

void collect(QtMsgType type, const QMessageLogContext& context, const QString& message) {
  if (message.startsWith(QStringLiteral("Paint check "))) {
    paintChecks() << message;
  }
  if (previousHandler() != nullptr) {
    previousHandler()(type, context, message);
  }
}

int repaintChecks(const QString& reason) {
  const QString start = QStringLiteral("Paint check %1: ").arg(reason);
  return static_cast<int>(std::count_if(paintChecks().cbegin(), paintChecks().cend(),
                                        [&start](const QString& line) { return line.startsWith(start); }));
}

void repaintRoundTests() {
  paintChecks().clear();
  previousHandler() = qInstallMessageHandler(collect);
  {
    QWidget window;
    window.resize(200, 100);
    QWidget* page = child(&window, QStringLiteral("startPage"), QRect(0, 0, 200, 100));
    QWidget* row = child(&window, QStringLiteral("titleRow"), QRect(0, 0, 200, 12));
    PaintWatch watch(nullptr);
    watch.watch(page, QStringLiteral("Start page"));
    watch.watch(row, QStringLiteral("title row"));
    window.show();
    CHECK(waitFor([&window] { return window.windowHandle() != nullptr && window.windowHandle()->isExposed(); },
                  2000));

    const QString shown = QStringLiteral("after the window was shown");
    watch.arm(shown);
    CHECK(waitFor([&shown] { return repaintChecks(shown) == 1; }, 3000));
    CHECK(PaintWatch::lastCheck() == shown + QStringLiteral(": painted and presented: Start page, title row"));

    // The window's own request for a frame: Qt repaints the whole window,
    // the round only watches (a page that paints itself without declaring
    // it opaque is painted with the window).
    const QString whole = QStringLiteral("after a repaint of the whole window");
    window.windowHandle()->requestUpdate();
    CHECK(waitFor([&whole] { return repaintChecks(whole) == 1; }, 3000));
    CHECK(PaintWatch::lastCheck() == whole + QStringLiteral(": painted and presented: Start page, title row"));
    // Hovering asks again and again: one round for the same widgets.
    window.windowHandle()->requestUpdate();
    waitFor([] { return false; }, 300);
    CHECK(repaintChecks(whole) == 1);
    // A test's request (the test driver's window-repaint, mitcad#4388)
    // starts a round again for the same widgets.
    CHECK(!watch.running());
    CHECK(watch.requestWindowRepaint());
    CHECK(waitFor([&whole] { return repaintChecks(whole) == 2; }, 3000));
    CHECK(PaintWatch::lastCheck() == whole + QStringLiteral(": painted and presented: Start page, title row"));
    CHECK(!watch.running());

    // A page declared opaque over all of the window is named in the result
    // (here an arming, which repaints every widget it watches).
    page->setAttribute(Qt::WA_OpaquePaintEvent);
    const QString again = QStringLiteral("after the Start page was left");
    watch.arm(again);
    CHECK(waitFor([&again] { return repaintChecks(again) == 1; }, 3000));
    CHECK(PaintWatch::lastCheck() ==
          again + QStringLiteral(": painted and presented: Start page, title row; opaque widgets cover the whole "
                                 "window: Start page"));
    CHECK(paintChecks().last().contains(QStringLiteral("; opaque widgets cover the whole window: Start page (")));
  }
  qInstallMessageHandler(previousHandler());
  previousHandler() = nullptr;
}

} // namespace

int paintWatchTests() {
  opaqueRuleTests();
  coverTests();
  repaintRoundTests();
  return failures;
}
MITCAD_UNIT_TEST(paintWatchTests);
