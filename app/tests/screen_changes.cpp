// SPDX-License-Identifier: MIT
// Open dialogs and windows follow the screens (mitcad#5442): a dialog off
// every screen's available area, or one placed while there was no screen
// and not moved since, is centred on its parent window and kept inside the
// screen; one the user moved that is fully on a screen stays; a main window
// off every screen comes onto the nearest one. The rules on given screens,
// then real dialogs on Qt's offscreen platform.
#include "UnitTests.hpp"
#include "framework/ScreenChanges.hpp"

#include <QCoreApplication>
#include <QDialog>
#include <QList>
#include <QObject>
#include <QPoint>
#include <QRect>
#include <QSize>
#include <QString>
#include <QWidget>

#include <cstdio>
#include <cstdlib>
#include <optional>

int screenChangesTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "screen changes: %s\n", message);
      ++failures;
    }
  };
  const auto at = [](const std::optional<QPoint>& top, const QPoint& expected) {
    return top.has_value() && *top == expected;
  };

  const QList<QRect> screen{QRect(0, 0, 1920, 1040)};
  const QRect parent(400, 200, 1200, 800); // its middle at (1000, 600)
  const QSize box(400, 200);

  check(at(dialogPlaceAgain(QRect(QPoint(-2400, -1800), box), parent, screen, false), QPoint(800, 500)),
        "a dialog off every screen is centred on its parent");
  check(at(dialogPlaceAgain(QRect(QPoint(-2400, -1800), box), parent, screen, true), QPoint(800, 500)),
        "a dialog moved off every screen is centred on its parent too");
  // The reported case: shown in the screen's corner while the remote
  // session had no screen, not moved since.
  check(at(dialogPlaceAgain(QRect(QPoint(0, 0), box), parent, screen, false), QPoint(800, 500)),
        "a dialog placed in the corner while there was no screen is centred on its parent");
  check(!dialogPlaceAgain(QRect(QPoint(10, 10), box), parent, screen, true).has_value(),
        "a dialog the user moved that is fully on a screen stays");
  check(!dialogPlaceAgain(QRect(QPoint(800, 500), box), parent, screen, false).has_value(),
        "a dialog centred on its parent already stays");
  check(at(dialogPlaceAgain(QRect(QPoint(1800, 100), box), parent, screen, true), QPoint(800, 500)),
        "a moved dialog partly off the screen is placed again");
  // Centred on a parent at the screen's edge, it would stick out: inside.
  check(at(dialogPlaceAgain(QRect(-500, 0, 600, 300), QRect(1700, 800, 400, 300), screen, false),
           QPoint(1320, 740)),
        "a dialog centred on a parent at the screen's edge is kept inside the screen");

  const QList<QRect> two{QRect(0, 0, 1920, 1040), QRect(1920, 0, 1280, 984)};
  check(!dialogPlaceAgain(QRect(QPoint(2000, 100), box), parent, two, true).has_value(),
        "a moved dialog fully on the second screen stays");
  check(at(dialogPlaceAgain(QRect(QPoint(2000, 100), box), parent, screen, true), QPoint(800, 500)),
        "the second screen removed, its dialog is centred on its parent");
  check(at(dialogPlaceAgain(QRect(QPoint(2000, 100), box), QRect(2200, 200, 600, 400), two, false),
           QPoint(2300, 300)),
        "a dialog goes on its parent's screen");
  check(at(dialogPlaceAgain(QRect(QPoint(3000, 100), box), QRect(), screen, false), QPoint(760, 420)),
        "a dialog without a parent is centred on the nearest screen");
  check(!dialogPlaceAgain(QRect(QPoint(-2400, -1800), box), parent, {}, false).has_value(),
        "with no screen nothing is placed");

  check(at(windowOntoScreen(QRect(5000, 5000, 800, 600), screen), QPoint(1120, 440)),
        "a main window off every screen comes onto the nearest one");
  check(at(windowOntoScreen(QRect(2000, 100, 800, 600), screen), QPoint(1120, 100)),
        "a main window beside the screen comes onto it at its height");
  check(!windowOntoScreen(QRect(1800, 900, 800, 600), screen).has_value(),
        "a main window partly on a screen stays");

  // Real dialogs: one moved off the screens, one the user moved on it.
  followScreenChanges();
  {
    const QRect room(0, 0, 1600, 1000);
    QWidget window;
    window.setGeometry(300, 200, 1000, 700);
    window.show();
    QDialog off(&window);
    off.resize(300, 150);
    off.show();
    off.move(-3000, -3000);
    QDialog kept(&window);
    kept.resize(300, 150);
    kept.show();
    kept.move(50, 60);
    const QPoint keptAt = kept.pos();
    placeWindowsAgain({room});
    check(room.contains(off.frameGeometry()), "a shown dialog off the screens is placed inside the screen");
    const QPoint offset = off.frameGeometry().center() - window.frameGeometry().center();
    check(std::abs(offset.x()) <= 4 && std::abs(offset.y()) <= 4,
          "a shown dialog off the screens is centred on its parent");
    check(kept.pos() == keptAt, "a shown dialog the user moved, fully on the screen, stays");
    off.hide();
    kept.hide();
    window.hide();
  }
  // The application's watcher goes again (its filter and connections with
  // it): it would place the dialogs of the tests after this one.
  QObject* watcher = QCoreApplication::instance()->findChild<QObject*>(QStringLiteral("mitcadScreenChanges"),
                                                                       Qt::FindDirectChildrenOnly);
  check(watcher != nullptr, "the application's watcher is found by its name");
  delete watcher;
  return failures;
}
MITCAD_UNIT_TEST(screenChangesTests);
