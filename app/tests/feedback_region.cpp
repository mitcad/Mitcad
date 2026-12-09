// SPDX-License-Identifier: MIT
// Send Feedback on a Region (mitcad#2616): the region a drag picks, in
// either direction and clipped to the screens, a click without a drag that
// cancels, and the overlay's input: the mouse's release takes the region,
// the command's key held through the drag takes it on its release, Esc and
// another button cancel, and every key is the overlay's while it is up.
// mitcad#3961: a blank screen grab (all black) gives the window's own
// picture of the region, and a blank one of that too is marked empty. On
// Qt's offscreen platform.
#include "UnitTests.hpp"
#include "report/FeedbackRegion.hpp"
#include "report/RegionPicker.hpp"

#include <QColor>
#include <QCoreApplication>
#include <QImage>
#include <QKeyEvent>
#include <QList>
#include <QMouseEvent>
#include <QPoint>
#include <QRect>
#include <QWidget>

#include <cstdio>

namespace {

struct Outcome {
  QRect picked;
  int pickedCount = 0;
  int canceledCount = 0;
};

void watch(mitcad::report::RegionPicker& picker, Outcome& outcome) {
  QObject::connect(&picker, &mitcad::report::RegionPicker::picked, [&outcome](const QRect& region) {
    outcome.picked = region;
    ++outcome.pickedCount;
  });
  QObject::connect(&picker, &mitcad::report::RegionPicker::canceled, [&outcome] { ++outcome.canceledCount; });
}

void sendMouse(QWidget* window, QEvent::Type type, const QPoint& global, Qt::MouseButton button,
               Qt::MouseButtons buttons) {
  QMouseEvent event(type, QPointF(window->mapFromGlobal(global)), QPointF(window->mapFromGlobal(global)),
                    QPointF(global), button, buttons, Qt::NoModifier);
  QCoreApplication::sendEvent(window, &event);
}

} // namespace

int feedbackRegionTests() {
  using namespace mitcad::report;
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "feedback region: %s\n", message);
      ++failures;
    }
  };

  // Two screens side by side, the right one shorter.
  const QList<QRect> screens = {QRect(0, 0, 1000, 800), QRect(1000, 0, 800, 600)};

  // A drag in either direction: the rectangle between its ends.
  check(regionFromDrag(QPoint(100, 120), QPoint(400, 320), screens) == QRect(100, 120, 300, 200),
        "a drag down and right");
  check(regionFromDrag(QPoint(400, 320), QPoint(100, 120), screens) == QRect(100, 120, 300, 200),
        "a drag up and left");
  check(regionFromDrag(QPoint(400, 120), QPoint(100, 320), screens) == QRect(100, 120, 300, 200),
        "a drag down and left");
  // Clipped to the screens: beyond the left edge, and below the shorter
  // screen across both.
  check(regionFromDrag(QPoint(-50, 100), QPoint(200, 300), screens) == QRect(0, 100, 200, 200),
        "clipped at the screens' left edge");
  check(regionFromDrag(QPoint(900, 500), QPoint(1100, 700), screens) == QRect(900, 500, 200, 200),
        "across two screens: the bounding box of the parts");
  check(regionFromDrag(QPoint(1500, 650), QPoint(1700, 750), screens).isNull(),
        "a drag below the shorter screen only, on no screen");
  // A click, or a drag of a few pixels, cancels.
  check(regionFromDrag(QPoint(300, 300), QPoint(300, 300), screens).isNull(), "a click picks nothing");
  check(regionFromDrag(QPoint(300, 300), QPoint(305, 400), screens).isNull(), "a narrow drag picks nothing");
  check(regionFromDrag(QPoint(-100, 300), QPoint(4, 400), screens).isNull(),
        "a drag that leaves less than the least side on the screens picks nothing");
  // The parts on each screen.
  const QList<QRect> parts = regionParts(QRect(900, 500, 200, 200), screens);
  check(parts.size() == 2 && parts.at(0) == QRect(900, 500, 100, 200) && parts.at(1) == QRect(1000, 500, 100, 100),
        "the region's part on each screen");
  check(regionParts(QRect(10, 10, 20, 20), screens).at(1).isNull(), "no part on a screen it does not touch");

  // The overlay's input. The area: a window over both screens.
  const QRect area(200, 100, 1200, 600);
  {
    RegionPicker picker(area, screens, Qt::Key_F9, nullptr);
    check(picker.parts() == QList<QRect>({QRect(200, 100, 800, 600), QRect(1000, 100, 400, 500)}),
          "one window per screen's part of the area");
    Outcome outcome;
    watch(picker, outcome);
    // Pressed once: the key released before the drag leaves it going.
    picker.keyRelease(Qt::Key_F9, false);
    picker.press(QPoint(900, 300), Qt::LeftButton);
    picker.move(QPoint(1100, 450));
    check(picker.dragging() && picker.dragged() == QRect(900, 300, 201, 151), "the dragged rectangle shows");
    picker.release(QPoint(1100, 450), Qt::LeftButton);
    check(outcome.pickedCount == 1 && outcome.picked == QRect(900, 300, 200, 150),
          "the mouse's release takes the region");
    check(picker.done() && picker.dragged().isNull(), "done after the region");
    picker.keyPress(Qt::Key_Escape);
    check(outcome.canceledCount == 0 && outcome.pickedCount == 1, "nothing more once done");
  }
  {
    // Held: the key's release during the drag takes the region; its
    // repeats do not.
    RegionPicker picker(area, screens, Qt::Key_F9, nullptr);
    Outcome outcome;
    watch(picker, outcome);
    picker.press(QPoint(600, 500), Qt::LeftButton);
    picker.move(QPoint(300, 200));
    picker.keyRelease(Qt::Key_F9, true);
    check(outcome.pickedCount == 0 && picker.dragging(), "a repeat of the held key does not take it");
    picker.keyRelease(Qt::Key_F10, false);
    check(outcome.pickedCount == 0, "another key's release does not take it");
    picker.keyRelease(Qt::Key_F9, false);
    check(outcome.pickedCount == 1 && outcome.picked == QRect(300, 200, 300, 300),
          "the held key's release takes the region dragged up and left");
    picker.release(QPoint(300, 200), Qt::LeftButton);
    check(outcome.pickedCount == 1 && outcome.canceledCount == 0, "the mouse's release after it does nothing");
  }
  {
    // A click without a drag cancels.
    RegionPicker picker(area, screens, Qt::Key_F9, nullptr);
    Outcome outcome;
    watch(picker, outcome);
    picker.press(QPoint(500, 400), Qt::LeftButton);
    picker.release(QPoint(502, 401), Qt::LeftButton);
    check(outcome.canceledCount == 1 && outcome.pickedCount == 0, "a click cancels");
  }
  {
    // Esc cancels, during a drag too.
    RegionPicker picker(area, screens, Qt::Key_F9, nullptr);
    Outcome outcome;
    watch(picker, outcome);
    picker.press(QPoint(500, 400), Qt::LeftButton);
    picker.move(QPoint(700, 600));
    picker.keyPress(Qt::Key_Escape);
    check(outcome.canceledCount == 1 && outcome.pickedCount == 0, "Esc cancels");
    picker.release(QPoint(700, 600), Qt::LeftButton);
    check(outcome.pickedCount == 0, "the release after Esc takes nothing");
  }
  {
    // Another button cancels.
    RegionPicker picker(area, screens, Qt::Key_F9, nullptr);
    Outcome outcome;
    watch(picker, outcome);
    picker.press(QPoint(500, 400), Qt::RightButton);
    check(outcome.canceledCount == 1, "the right button cancels");
  }
  {
    // Through its windows: they hold the mouse and the keys, take every
    // shortcut, and pass the drag on.
    QWidget owner;
    owner.setGeometry(area);
    RegionPicker picker(area, screens, Qt::Key_F9, &owner);
    Outcome outcome;
    watch(picker, outcome);
    check(picker.start(), "the overlay shows");
    const QList<QWidget*> windows = picker.windows();
    check(windows.size() == 2 && windows.at(0)->isVisible() && windows.at(1)->isVisible(), "both windows show");
    QWidget* grabber = QWidget::mouseGrabber();
    check(grabber != nullptr && windows.contains(grabber) && QWidget::keyboardGrabber() == grabber,
          "a window of the overlay holds the mouse and the keys");
    if (grabber != nullptr) {
      QKeyEvent offer(QEvent::ShortcutOverride, Qt::Key_F6, Qt::NoModifier);
      offer.ignore();
      QCoreApplication::sendEvent(grabber, &offer);
      check(offer.isAccepted(), "no shortcut under the overlay");
      sendMouse(grabber, QEvent::MouseButtonPress, QPoint(250, 150), Qt::LeftButton, Qt::LeftButton);
      sendMouse(grabber, QEvent::MouseMove, QPoint(450, 300), Qt::NoButton, Qt::LeftButton);
      sendMouse(grabber, QEvent::MouseButtonRelease, QPoint(450, 300), Qt::LeftButton, Qt::NoButton);
    }
    check(outcome.pickedCount == 1 && outcome.picked == QRect(250, 150, 200, 150), "the drag on the overlay");
    check(windows.size() == 2 && !windows.at(0)->isVisible() && !windows.at(1)->isVisible(),
          "the overlay hides once the region is taken");
    check(QWidget::mouseGrabber() == nullptr && QWidget::keyboardGrabber() == nullptr,
          "the mouse and the keys are let go");
  }
  {
    // An area on no screen shows nothing.
    RegionPicker picker(QRect(5000, 5000, 100, 100), screens, Qt::Key_F9, nullptr);
    check(!picker.start() && picker.windows().isEmpty(), "no overlay off the screens");
  }

  // mitcad#3961: a blank screen grab (all black, as a compositor or the 3D
  // view drawn by the graphics card gives it) is not the region's picture.
  {
    QImage black(1196, 928, QImage::Format_RGB32);
    black.fill(Qt::black);
    QImage gray(40, 30, QImage::Format_ARGB32);
    gray.fill(QColor(128, 128, 128));
    QImage marked = black.copy();
    marked.setPixel(600, 500, qRgb(1, 0, 0));
    QImage indexed(16, 16, QImage::Format_Grayscale8);
    indexed.fill(0);
    check(isBlankPicture(QImage()), "no picture is blank");
    check(isBlankPicture(black), "an all-black picture is blank");
    check(isBlankPicture(gray), "a picture of one color is blank");
    check(isBlankPicture(indexed), "a blank picture in another format is blank");
    check(!isBlankPicture(marked), "one pixel of another color is a picture");
  }
  {
    // The window's own picture at device pixel ratio 2, its corner at
    // (100, 50) on the screen: the region's part of it, in device pixels.
    QImage window(400, 300, QImage::Format_RGB32);
    window.fill(Qt::white);
    for (int y = 40; y < 80; ++y) {
      for (int x = 60; x < 120; ++x) {
        window.setPixel(x, y, qRgb(200, 0, 0));
      }
    }
    window.setDevicePixelRatio(2.0);
    const QImage part = cropWindowPicture(window, QPoint(100, 50), QRect(130, 70, 30, 20));
    check(part.size() == QSize(60, 40) && part.devicePixelRatio() == 1.0, "the region's part in device pixels");
    check(part.pixel(0, 0) == qRgb(200, 0, 0) && part.pixel(59, 39) == qRgb(200, 0, 0),
          "the region's part is the window's pixels under it");
    const QImage clipped = cropWindowPicture(window, QPoint(100, 50), QRect(280, 180, 100, 100));
    check(clipped.size() == QSize(40, 40), "a region over the window's edge is clipped to the window");
    check(cropWindowPicture(window, QPoint(100, 50), QRect(0, 0, 50, 40)).isNull(),
          "a region off the window has no part of it");
  }
  {
    // regionPicked's choice: an all-black grab gives the window's own
    // picture (the view's frame in it); a good grab stays as it is.
    QImage black(1196, 928, QImage::Format_RGB32);
    black.fill(Qt::black);
    QImage own(1196, 928, QImage::Format_RGB32);
    own.fill(QColor(230, 230, 230));
    for (int y = 300; y < 600; ++y) {
      for (int x = 400; x < 800; ++x) {
        own.setPixel(x, y, qRgb(90, 120, 160)); // the model in the view's frame
      }
    }
    int asked = 0;
    const auto window = [&asked, &own] {
      ++asked;
      return own;
    };
    const RegionPicture fromBlack = chooseRegionPicture(black, window);
    check(asked == 1 && fromBlack.image == own && !fromBlack.blank, "an all-black grab gives the fallback picture");
    check(fromBlack.source == QLatin1String("the window (the screen's picture was blank)"),
          "the log says the screen's picture was blank");
    const RegionPicture fromNothing = chooseRegionPicture(QImage(), window);
    check(asked == 2 && fromNothing.image == own && !fromNothing.blank, "an unread screen gives the fallback picture");
    check(fromNothing.source == QLatin1String("the window (the screen could not be read)"),
          "the log says the screen could not be read");
    const RegionPicture fromScreen = chooseRegionPicture(own, [&asked] {
      ++asked;
      return QImage();
    });
    check(asked == 2 && fromScreen.image == own && !fromScreen.blank &&
              fromScreen.source == QLatin1String("the screen"),
          "a good grab is kept, the window not asked");
    // The fallback blank too: the form is told, nothing attached silently.
    const RegionPicture bothBlank = chooseRegionPicture(black, [&black] { return black; });
    check(bothBlank.blank && bothBlank.image == black, "a blank fallback is marked empty");
    const RegionPicture none = chooseRegionPicture(black, [] { return QImage(); });
    check(none.blank, "no fallback picture is marked empty");
  }
  return failures;
}
MITCAD_UNIT_TEST(feedbackRegionTests);
