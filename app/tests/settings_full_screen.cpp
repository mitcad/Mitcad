// SPDX-License-Identifier: MIT
// The macOS Settings window over a design in the system's full screen
// (mitcad#7289, GitHub mitcad/Mitcad#2014, framework/SettingsFullScreen.hpp),
// on a system of the test's own that notes what it is asked:
// - with the design in a window, nothing is asked of the system;
// - over a full-screen design Settings is an auxiliary window before it is
//   shown and attached after, and let go before it is hidden;
// - open already in another Space, it is hidden and shown again, one time;
// - the design's window on its way out of full screen lets it go first, and
//   makes it ordinary at the end; asked for on the way in, it is attached at
//   the end; open before and not asked for, it is left alone;
// - it follows its design to another document window.
// app.ui-macos-settings-full-screen checks the real Spaces.
#include "UnitTests.hpp"
#include "framework/SettingsFullScreen.hpp"

#include <cstdio>
#include <functional>
#include <utility>

#include <QCoreApplication>
#include <QMainWindow>
#include <QShowEvent>
#include <QStackedWidget>
#include <QString>
#include <QStringList>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "settings_full_screen.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)
#define ASKED(...) checkAsked(QStringList{__VA_ARGS__}, __LINE__)

using mitcad::SettingsFullScreen;

// Two document windows, the design's page in the first.
QMainWindow* first = nullptr;
QMainWindow* second = nullptr;
// What the system has and was asked.
QWidget* fullScreen = nullptr;
bool together = false;
QStringList asked;
std::function<void(bool, bool)> changed;

void checkAsked(const QStringList& expected, int line) {
  if (asked != expected) {
    std::fprintf(stderr, "settings_full_screen.cpp:%d: check failed: asked [%s], not [%s]\n", line,
                 qPrintable(asked.join(QStringLiteral(", "))), qPrintable(expected.join(QStringLiteral(", "))));
    ++failures;
  }
  asked.clear();
}

QString nameOf(const QWidget* window) {
  return window == first ? QStringLiteral("first") : window == second ? QStringLiteral("second") : QStringLiteral("?");
}

QString shown(const QWidget* settings) {
  return settings->isVisible() ? QStringLiteral("shown") : QStringLiteral("hidden");
}

SettingsFullScreen::System testSystem() {
  SettingsFullScreen::System system;
  system.fullScreen = [](QWidget* design) { return design == fullScreen; };
  system.together = [](QWidget*, QWidget*) { return together; };
  system.setAuxiliary = [](QWidget*, bool on) {
    asked << (on ? QStringLiteral("auxiliary") : QStringLiteral("ordinary"));
  };
  system.attach = [](QWidget* settings, QWidget* design) {
    asked << QStringLiteral("attach to %1 %2").arg(nameOf(design), shown(settings));
  };
  system.detach = [](QWidget* settings) { asked << QStringLiteral("detach %1").arg(shown(settings)); };
  system.follow = [](QWidget*, QObject*, std::function<void(bool, bool)> call) { changed = std::move(call); };
  return system;
}

// Calls it as SettingsWindow does.
class Settings : public QWidget {
public:
  explicit Settings(QWidget* design) : QWidget(design, Qt::Window), part(new SettingsFullScreen(this, testSystem())) {}
  // As ViewController::showPreferences does with an open one.
  void again() {
    part->beforeShowAgain();
    show();
  }
  void setVisible(bool visible) override {
    if (!visible) part->beforeHidden();
    QWidget::setVisible(visible);
    if (visible) part->afterShown();
  }
  SettingsFullScreen* part;
  int shows = 0;

protected:
  void showEvent(QShowEvent* event) override {
    QWidget::showEvent(event);
    ++shows;
    part->beforeShown();
  }
};

void moveDesign(QWidget* design, QMainWindow* to) {
  static_cast<QStackedWidget*>(to->centralWidget())->addWidget(design);
  QCoreApplication::processEvents();
}

void tests() {
  QMainWindow one;
  QMainWindow two;
  first = &one;
  second = &two;
  one.setCentralWidget(new QStackedWidget);
  two.setCentralWidget(new QStackedWidget);
  auto* design = new QWidget;
  moveDesign(design, first);
  one.show();
  two.show();
  Settings settings(design);

  // In a window: as ever.
  fullScreen = nullptr;
  settings.show();
  settings.again();
  settings.hide();
  ASKED();
  CHECK(settings.shows == 1);

  // Full screen: the first show, asked for again, and hidden.
  fullScreen = first;
  settings.show();
  ASKED(QStringLiteral("auxiliary"), QStringLiteral("attach to first shown"));
  settings.again();
  ASKED();
  CHECK(settings.shows == 2);
  settings.hide();
  ASKED(QStringLiteral("detach shown"));
  settings.show();
  ASKED(QStringLiteral("attach to first shown"));

  // Left: let go before the design's window moves, ordinary at the end, and
  // never hidden.
  changed(false, false);
  ASKED(QStringLiteral("detach shown"));
  fullScreen = nullptr;
  changed(false, true);
  ASKED(QStringLiteral("ordinary"));
  CHECK(settings.isVisible());
  CHECK(settings.shows == 3);

  // Open before the design enters full screen: left alone until it is asked
  // for, then brought from the other Space.
  together = false;
  changed(true, false);
  fullScreen = first;
  changed(true, true);
  ASKED();
  settings.again();
  ASKED(QStringLiteral("auxiliary"), QStringLiteral("attach to first shown"));
  CHECK(settings.isVisible());
  CHECK(settings.shows == 4);
  changed(false, false);
  fullScreen = nullptr;
  changed(false, true);
  ASKED(QStringLiteral("detach shown"), QStringLiteral("ordinary"));

  // Asked for on the way in: attached at its end.
  changed(true, false);
  settings.again();
  ASKED(QStringLiteral("auxiliary"));
  fullScreen = first;
  changed(true, true);
  ASKED(QStringLiteral("attach to first shown"));

  // The design moved to a window that is not in full screen, and back.
  int shows = settings.shows;
  moveDesign(design, second);
  ASKED(QStringLiteral("detach shown"), QStringLiteral("ordinary"));
  CHECK(settings.isVisible());
  CHECK(settings.shows == shows + 1);
  moveDesign(design, first);
  ASKED();
  // In view together already: attached where it is, not hidden first.
  together = true;
  shows = settings.shows;
  settings.again();
  ASKED(QStringLiteral("auxiliary"), QStringLiteral("attach to first shown"));
  CHECK(settings.shows == shows);

  // From one full screen to another.
  moveDesign(design, second);
  fullScreen = second;
  asked.clear();
  settings.again();
  ASKED(QStringLiteral("auxiliary"), QStringLiteral("attach to second shown"));

  // Closed: let go before it is hidden, once.
  settings.part->beforeClosed();
  settings.hide();
  ASKED(QStringLiteral("detach shown"));

  // Without a design nothing is done.
  Settings alone(nullptr);
  alone.show();
  alone.again();
  alone.hide();
  ASKED();
}

} // namespace

int settingsFullScreenTests() {
  failures = 0;
  tests();
  changed = nullptr;
  first = nullptr;
  second = nullptr;
  fullScreen = nullptr;
  return failures;
}
MITCAD_UNIT_TEST(settingsFullScreenTests);
