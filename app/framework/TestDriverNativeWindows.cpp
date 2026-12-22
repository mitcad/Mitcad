// SPDX-License-Identifier: MIT
// Test steps for the design window's native windows (mitcad#2152; see
// TestDriver.hpp): expect-design-native, whether the 3D view or one of its
// parents below the top-level window has a native window of its own, and
// expect-screen-beside-cards, the screen as the system shows it just beside
// the Floating cards. A design window made native before it sat in its
// frame (the 3D mouse's driver asking for its winId(), mitcad#2059 on
// Linux, mitcad#2152 on Windows) painted the cards' translucent margins
// black: the screen beside a card was black, not the view's background.
// And expect-screen-shows-view (mitcad#5171): the screen shows the 3D
// view's own frame where nothing covers the view.
#include "TestDriver.hpp"

#include <algorithm>
#include <array>
#include <cstdlib>
#include <memory>

#include <QColor>
#include <QDir>
#include <QFileInfo>
#include <QImage>
#include <QOpenGLWidget>
#include <QPixmap>
#include <QPoint>
#include <QPointer>
#include <QRect>
#include <QScreen>
#include <QStringList>
#include <QWidget>
#include <QtLogging>

namespace mitcad {
namespace {

using Rgb = std::array<int, 3>;

// The mean colour of the 4 x 4 device pixels at `at` (device pixels) of
// the image; false when they are not all in it.
bool meanAt(const QImage& image, const QPoint& at, Rgb& mean) {
  if (!image.rect().contains(QRect(at, QSize(4, 4)))) {
    return false;
  }
  Rgb sum{};
  for (int y = at.y(); y < at.y() + 4; ++y) {
    for (int x = at.x(); x < at.x() + 4; ++x) {
      const QRgb pixel = image.pixel(x, y);
      sum[0] += qRed(pixel);
      sum[1] += qGreen(pixel);
      sum[2] += qBlue(pixel);
    }
  }
  for (int& channel : sum) {
    channel /= 16;
  }
  mean = sum;
  return true;
}

int difference(const Rgb& a, const Rgb& b) {
  return std::abs(a[0] - b[0]) + std::abs(a[1] - b[1]) + std::abs(a[2] - b[2]);
}

QString rgbText(const Rgb& color) {
  return QStringLiteral("%1 %2 %3").arg(color[0]).arg(color[1]).arg(color[2]);
}

QPoint toDevice(const QPoint& logical, qreal ratio) {
  return QPoint(qRound(logical.x() * ratio), qRound(logical.y() * ratio));
}

// Whether the image has one colour all over (a screen that shows no window).
bool uniform(const QImage& image) {
  if (image.isNull()) {
    return true;
  }
  const QRgb first = image.pixel(0, 0);
  const int stepX = std::max(1, image.width() / 64);
  const int stepY = std::max(1, image.height() / 64);
  for (int y = 0; y < image.height(); y += stepY) {
    for (int x = 0; x < image.width(); x += stepX) {
      if (image.pixel(x, y) != first) {
        return false;
      }
    }
  }
  return true;
}

} // namespace

bool TestDriver::runNativeWindowStep(const QString& name, const QStringList& a, int line) {
  if (name == QLatin1String("expect-design-native")) {
    // expect-design-native yes|no: the 3D view and its parents up to the
    // top-level window (the document frame), the top level not counted.
    // Logged "Design native windows: none" or the classes and names of
    // those that have one.
    const QString wanted = a.at(0);
    if (wanted != QLatin1String("yes") && wanted != QLatin1String("no")) {
      fail(line, QStringLiteral("expect-design-native yes|no, not '%1'").arg(wanted));
      return true;
    }
    QWidget* view = viewer();
    if (view == nullptr) {
      fail(line, QStringLiteral("expect-design-native needs the 3D view"));
      return true;
    }
    QStringList native;
    for (QWidget* widget = view; widget != nullptr && !widget->isWindow(); widget = widget->parentWidget()) {
      if (widget->internalWinId() != 0) {
        const QString object = widget->objectName();
        native << (object.isEmpty() ? QString::fromLatin1(widget->metaObject()->className())
                                    : QStringLiteral("%1 %2").arg(QString::fromLatin1(widget->metaObject()->className()),
                                                                  object));
      }
    }
    const QString found = native.isEmpty() ? QStringLiteral("none") : native.join(QStringLiteral(", "));
    qDebug().noquote() << QStringLiteral("Design native windows: %1").arg(found);
    if (native.isEmpty() == (wanted == QLatin1String("yes"))) {
      fail(line, wanted == QLatin1String("yes")
                     ? QStringLiteral("the design window has no native window of its own")
                     : QStringLiteral("the design window has native windows of its own: %1").arg(found));
    }
    return true;
  }
  if (name == QLatin1String("expect-screen-beside-cards")) {
    // expect-screen-beside-cards <card>...: the screen as the system shows
    // it (QScreen::grabWindow of the screen, not Qt's own picture of the
    // window), 6 px right of each named Floating card at its middle, has
    // the colour it has 60 px further right, over the view (the view's
    // background): no dark frame round the card (as
    // tools/ui-space-mouse-no-daemon-test.sh on Linux). Where the system
    // draws no window (SSH's session 0 on Windows: Qt never exposes the
    // window there), the screen is all one colour or does not show the
    // view's own frame: logged "Screen beside cards: not drawn here, not
    // checked", not a failure. A card that is not shown is noted. At least
    // two cards are checked when the screen is drawn.
    auto* view = qobject_cast<QOpenGLWidget*>(viewer());
    QWidget* top = view != nullptr ? view->window() : nullptr;
    QScreen* screen = top != nullptr ? top->screen() : nullptr;
    if (view == nullptr || screen == nullptr || !top->isVisible()) {
      fail(line, QStringLiteral("expect-screen-beside-cards needs a shown window with the 3D view"));
      return true;
    }
    const QPoint origin = top->mapToGlobal(QPoint(0, 0));
    const QPoint inScreen = origin - screen->geometry().topLeft();
    const QPixmap grabbed = screen->grabWindow(0, inScreen.x(), inScreen.y(), top->width(), top->height());
    const QImage shot = grabbed.toImage().convertToFormat(QImage::Format_RGB32);
    const qreal shotRatio = grabbed.devicePixelRatio();
    const QImage frame = view->grabFramebuffer().convertToFormat(QImage::Format_RGB32);
    const qreal frameRatio = frame.devicePixelRatio();
    bool drawn = !uniform(shot);
    int checked = 0;
    QStringList failures;
    for (const QString& cardName : a) {
      QWidget* card = nullptr;
      const QList<QWidget*> matches = top->findChildren<QWidget*>(cardName);
      for (QWidget* candidate : matches) {
        if (candidate->isVisible()) {
          card = candidate;
          break;
        }
      }
      if (card == nullptr) {
        qDebug().noquote() << QStringLiteral("Screen beside cards: %1 is not shown").arg(cardName);
        continue;
      }
      const QRect area(card->mapToGlobal(QPoint(0, 0)) - origin, card->size());
      const QPoint besideAt(area.right() + 1 + 6, area.center().y() - 2);
      const QPoint viewAt(besideAt.x() + 60, besideAt.y());
      Rgb beside{};
      Rgb background{};
      Rgb ownFrame{};
      if (!meanAt(shot, toDevice(besideAt, shotRatio), beside) ||
          !meanAt(shot, toDevice(viewAt, shotRatio), background) ||
          !meanAt(frame, toDevice(view->mapFrom(top, viewAt), frameRatio), ownFrame)) {
        qDebug().noquote() << QStringLiteral("Screen beside cards: no view beside %1").arg(cardName);
        continue;
      }
      // The screen shows the view's own frame there, or it draws nothing.
      if (difference(background, ownFrame) > 60) {
        drawn = false;
      }
      if (!drawn) {
        break;
      }
      const int off = difference(beside, background);
      const bool dark = *std::max_element(beside.begin(), beside.end()) < 40;
      if (off > 60 || dark) {
        failures << QStringLiteral("beside %1 the screen is %2, the view's background %3: a dark frame round the card")
                        .arg(cardName, rgbText(beside), rgbText(background));
      } else {
        qDebug().noquote() << QStringLiteral("Screen beside cards: beside %1 the view's background (%2, %3)")
                                  .arg(cardName, rgbText(beside), rgbText(background));
      }
      ++checked;
    }
    if (!drawn) {
      qDebug().noquote() << QStringLiteral("Screen beside cards: not drawn here, not checked");
      return true;
    }
    if (!failures.isEmpty()) {
      fail(line, failures.join(QStringLiteral("; ")));
    } else if (checked < 2) {
      fail(line, QStringLiteral("fewer than two Floating cards to check beside (%1)").arg(checked));
    }
    return true;
  }
  if (name == QLatin1String("expect-screen-shows-view")) {
    // expect-screen-shows-view [<png>]: the screen as the system shows it
    // (QScreen::grabWindow, what the X server holds) shows the 3D view's
    // own frame (grabFramebuffer) wherever no other widget covers the view
    // (mitcad#5171: after another design's tab was closed, the remaining
    // view was black or garbled). Compared on a grid of points every 8
    // pixels; a point is off when its colour differs by more than 60 (the
    // sum of the channels); at most 3 % of them may be off (text over the
    // view that takes no clicks). Polled for up to 6 s (a frame still on its
    // way). With <png>, the window as the screen shows it is saved there
    // and the view's own frame beside it (<png> with "-frame" before
    // ".png"), at each poll, for a look at a failed or a reproducing run.
    // Logged "Screen shows the view: <off> of <points> points differ from
    // its own frame"; where the screen cannot be read at all (a platform
    // that refuses it), "Screen shows the view: the screen cannot be read
    // here, not checked". For X11 displays, which draw every window.
    auto* view = qobject_cast<QOpenGLWidget*>(viewer());
    QWidget* top = view != nullptr ? view->window() : nullptr;
    if (view == nullptr || top == nullptr || !top->isVisible() || !view->isVisible() || top->screen() == nullptr) {
      fail(line, QStringLiteral("expect-screen-shows-view needs a shown window with its 3D view shown"));
      return true;
    }
    const QString picture = a.isEmpty() ? QString() : a.at(0);
    if (!picture.isEmpty()) {
      QDir().mkpath(QFileInfo(picture).absolutePath());
    }
    QPointer<QOpenGLWidget> guarded(view);
    auto result = std::make_shared<QString>();
    whenReady(
        [this, guarded, picture, result] {
          if (guarded.isNull()) {
            m_waitDetail = QStringLiteral("the 3D view is gone");
            return false;
          }
          QOpenGLWidget* shown = guarded.data();
          QWidget* window = shown->window();
          QScreen* screen = window->screen();
          if (screen == nullptr) {
            m_waitDetail = QStringLiteral("the window has no screen");
            return false;
          }
          const QPoint origin = window->mapToGlobal(QPoint(0, 0));
          const QPoint inScreen = origin - screen->geometry().topLeft();
          const QPixmap grabbed = screen->grabWindow(0, inScreen.x(), inScreen.y(), window->width(), window->height());
          const QImage shot = grabbed.toImage().convertToFormat(QImage::Format_RGB32);
          if (shot.isNull()) {
            *result = QStringLiteral("Screen shows the view: the screen cannot be read here, not checked");
            return true;
          }
          const qreal shotRatio = grabbed.devicePixelRatio();
          const QImage frame = shown->grabFramebuffer().convertToFormat(QImage::Format_RGB32);
          const qreal frameRatio = frame.devicePixelRatio();
          if (!picture.isEmpty()) {
            shot.save(picture);
            QString framePicture = picture;
            if (framePicture.endsWith(QLatin1String(".png"))) {
              framePicture.chop(4);
            }
            frame.save(framePicture + QStringLiteral("-frame.png"));
          }
          const QPoint viewInWindow = shown->mapTo(window, QPoint(0, 0));
          int points = 0;
          int off = 0;
          QString firstOff;
          constexpr int kStep = 8;
          for (int y = 2; y < shown->height() - 2; y += kStep) {
            for (int x = 2; x < shown->width() - 2; x += kStep) {
              const QPoint inWindow = viewInWindow + QPoint(x, y);
              // Only where the view itself is on top (childAt leaves out the
              // widgets that take no clicks).
              if (window->childAt(inWindow) != shown) {
                continue;
              }
              const QPoint atShot = toDevice(inWindow, shotRatio);
              const QPoint atFrame = toDevice(QPoint(x, y), frameRatio);
              if (!shot.rect().contains(atShot) || !frame.rect().contains(atFrame)) {
                continue;
              }
              const QRgb s = shot.pixel(atShot);
              const QRgb f = frame.pixel(atFrame);
              const Rgb onScreen{qRed(s), qGreen(s), qBlue(s)};
              const Rgb own{qRed(f), qGreen(f), qBlue(f)};
              ++points;
              if (difference(onScreen, own) > 60) {
                if (off == 0) {
                  firstOff = QStringLiteral("first at %1,%2 of the view: the screen %3, the frame %4")
                                 .arg(x)
                                 .arg(y)
                                 .arg(rgbText(onScreen), rgbText(own));
                }
                ++off;
              }
            }
          }
          const QString counted =
              QStringLiteral("%1 of %2 points differ from its own frame").arg(off).arg(points);
          if (points < 100) {
            m_waitDetail = QStringLiteral("only %1 points of the view are not covered by other widgets").arg(points);
            return false;
          }
          if (off * 100 > points * 3) {
            m_waitDetail = QStringLiteral("%1; %2").arg(counted, firstOff);
            return false;
          }
          *result = QStringLiteral("Screen shows the view: %1").arg(counted);
          return true;
        },
        6, QStringLiteral("the screen does not show the 3D view's own frame"),
        [result] { qDebug().noquote() << *result; });
    return true;
  }
  return false;
}

// This file's steps (mitcad#2173): their specs, run by its run function before the others.
namespace {

const TestDriver::StepSpec kStepSpecs[] = {
    // The design window's native windows and the screen beside the
    // Floating cards (mitcad#2152, TestDriverNativeWindows.cpp).
    {"expect-design-native", 1, 1, TestDriver::kIdle},
    {"expect-screen-beside-cards", 1, 3, TestDriver::kIdle},
    // The screen shows the 3D view's own frame (mitcad#5171).
    {"expect-screen-shows-view", 0, 1, TestDriver::kIdle},
};

} // namespace

const TestDriver::StepArea TestDriver::kNativeWindowSteps{
    kStepSpecs, std::size(kStepSpecs), nullptr};

} // namespace mitcad
