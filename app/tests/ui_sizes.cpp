// SPDX-License-Identifier: MIT
// Preferences › Display › Text size, Icon size and Font (mitcad#1556,
// framework/UiSizes.hpp): uiIconSize and uiRoomSize at a run's sizes; the
// application font that applyTextAndIconSize gives. The application font and
// the run's sizes are put back afterwards.
#include "UnitTests.hpp"
#include "framework/UiSizes.hpp"

#include <cmath>
#include <cstdio>

#include <QApplication>
#include <QByteArray>
#include <QFont>
#include <QFontDatabase>
#include <QSettings>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "ui_sizes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

void sizeTests() {
  namespace detail = mitcad::ui_sizes_detail;
  const int text = detail::textPercent;
  const int icon = detail::iconPercent;
  // 100 %: the sizes as they are.
  detail::textPercent = 100;
  detail::iconPercent = 100;
  CHECK(mitcad::uiIconSize(18) == 18);
  CHECK(mitcad::uiRoomSize(26) == 26);
  // Icons at 150 %, text at 80 %: icons grow, rooms with the larger.
  detail::textPercent = 80;
  detail::iconPercent = 150;
  CHECK(mitcad::uiIconSize(18) == 27);
  CHECK(mitcad::uiIconSize(QSize(18, 12)) == QSize(27, 18));
  CHECK(mitcad::uiRoomSize(26) == 39);
  CHECK(std::abs(mitcad::uiTextScale() - 0.8) < 1e-9);
  // Icons at 80 %: rounded, never smaller than 1; rooms never below 100 %.
  detail::textPercent = 80;
  detail::iconPercent = 80;
  CHECK(mitcad::uiIconSize(18) == 14);
  CHECK(mitcad::uiIconSize(28) == 22);
  CHECK(mitcad::uiIconSize(1) == 1);
  CHECK(mitcad::uiRoomSize(26) == 26);
  // Text at 200 %: rooms double.
  detail::textPercent = 200;
  CHECK(mitcad::uiRoomSize(26) == 52);
  // Command panel icon size (mitcad#7665): none chosen, the panel's icons and
  // their buttons are at Icon size; one chosen takes its place there, larger
  // or smaller, and the toolbar's icons and the panel's width stay.
  const int panel = detail::panelIconPercent;
  detail::panelIconPercent = mitcad::kPanelIconSizeUnset;
  detail::textPercent = 100;
  detail::iconPercent = 120;
  CHECK(mitcad::panelIconSize(20) == 24);
  CHECK(mitcad::panelRoomSize(30) == mitcad::uiRoomSize(30));
  detail::iconPercent = 100;
  detail::panelIconPercent = 150;
  CHECK(mitcad::panelIconSize(20) == 30);
  CHECK(mitcad::panelRoomSize(30) == 45);
  CHECK(mitcad::uiIconSize(30) == 30);
  CHECK(mitcad::commandPanelMinimumWidth() == 300);
  detail::iconPercent = 200;
  detail::panelIconPercent = 80;
  CHECK(mitcad::panelIconSize(20) == 16);
  CHECK(mitcad::panelRoomSize(30) == 30);
  detail::panelIconPercent = panel;
  // The Docked Command panel (mitcad#1825): 300 px at the default sizes and
  // at 80 %, twice that at 200 %; a remembered width below it is raised.
  detail::textPercent = 100;
  detail::iconPercent = 100;
  CHECK(mitcad::commandPanelMinimumWidth() == 300);
  CHECK(mitcad::commandPanelWidth(0) == 300);
  CHECK(mitcad::commandPanelWidth(420) == 420);
  detail::textPercent = 80;
  detail::iconPercent = 80;
  CHECK(mitcad::commandPanelMinimumWidth() == 300);
  detail::textPercent = 200;
  detail::iconPercent = 200;
  CHECK(mitcad::commandPanelMinimumWidth() == 600);
  CHECK(mitcad::commandPanelWidth(420) == 600);
  CHECK(mitcad::commandPanelWidth(700) == 700);
  detail::textPercent = 120;
  detail::iconPercent = 150;
  CHECK(mitcad::commandPanelMinimumWidth() == 450);
  // A room that holds a line of text (mitcad#2956): the room at Text size,
  // and never less than the line in the font as it is plus its padding,
  // as when the system's own text size makes the font larger at 100 %.
  detail::textPercent = 100;
  detail::iconPercent = 100;
  CHECK(mitcad::uiTextRoomSize(26, 16, 10) == 26);
  CHECK(mitcad::uiTextRoomSize(26, 14, 10) == 26);
  CHECK(mitcad::uiTextRoomSize(26, 28, 10) == 38);
  CHECK(mitcad::uiTextRoomSize(24, 28, 8) == 36);
  detail::textPercent = 200;
  CHECK(mitcad::uiTextRoomSize(26, 32, 10) == 52);
  CHECK(mitcad::uiTextRoomSize(26, 50, 10) == 60);
  detail::textPercent = text;
  detail::iconPercent = icon;
}

// The system's own text size (mitcad#2956): MITCAD_TEST_SYSTEM_TEXT_SIZE
// makes the application font that many percent larger, as the system's text
// size does, and the rooms grow with it; nothing from the variable without
// it or outside 50 to 400 (on Windows the system's own setting is read then,
// so only the font is checked there).
void systemTextSizeTests() {
  namespace detail = mitcad::ui_sizes_detail;
  const QFont kept = QApplication::font();
  const int system = detail::systemPercent;
  const int text = detail::textPercent;
  const int icon = detail::iconPercent;
  const QByteArray variable("MITCAD_TEST_SYSTEM_TEXT_SIZE");
  const bool wasSet = qEnvironmentVariableIsSet(variable.constData());
  const QByteArray was = qgetenv(variable.constData());
  QFont start = kept;
  start.setPointSizeF(8.0);
  detail::textPercent = 100;
  detail::iconPercent = 100;

  QApplication::setFont(start);
  qunsetenv(variable.constData());
  mitcad::SystemTextSize size = mitcad::applySystemTextSize();
  CHECK(std::abs(QApplication::font().pointSizeF() - 8.0) < 1e-6);
#ifndef Q_OS_WIN
  CHECK(size.percent == 100);
  CHECK(size.source.isEmpty());
  CHECK(mitcad::uiRoomSize(26) == 26);
#endif

  qputenv(variable.constData(), "175");
  size = mitcad::applySystemTextSize();
  CHECK(size.percent == 175);
  CHECK(size.source == QStringLiteral("MITCAD_TEST_SYSTEM_TEXT_SIZE"));
  CHECK(std::abs(QApplication::font().pointSizeF() - 14.0) < 1e-6);
  // The rooms and the Command panel's width as at Text size 175 %; Text
  // size on top of it multiplies; Icon size where larger.
  CHECK(detail::systemPercent == 175);
  CHECK(mitcad::uiRoomSize(26) == 46);
  CHECK(mitcad::commandPanelMinimumWidth() == 525);
  detail::textPercent = 80;
  CHECK(mitcad::uiRoomSize(100) == 140);
  detail::iconPercent = 200;
  CHECK(mitcad::uiRoomSize(100) == 200);
  detail::textPercent = 100;
  detail::iconPercent = 100;

  QApplication::setFont(start);
  qputenv(variable.constData(), "500");
  size = mitcad::applySystemTextSize();
  CHECK(std::abs(QApplication::font().pointSizeF() - 8.0) < 1e-6);
  CHECK(size.source != QStringLiteral("MITCAD_TEST_SYSTEM_TEXT_SIZE"));
  qputenv(variable.constData(), "large");
  size = mitcad::applySystemTextSize();
  CHECK(std::abs(QApplication::font().pointSizeF() - 8.0) < 1e-6);
  CHECK(size.source != QStringLiteral("MITCAD_TEST_SYSTEM_TEXT_SIZE"));
#ifndef Q_OS_WIN
  CHECK(size.percent == 100);
#endif

  if (wasSet) {
    qputenv(variable.constData(), was);
  } else {
    qunsetenv(variable.constData());
  }
  QApplication::setFont(kept);
  detail::systemPercent = system;
  detail::textPercent = text;
  detail::iconPercent = icon;
}

void applyTests() {
  namespace detail = mitcad::ui_sizes_detail;
  const QFont kept = QApplication::font();
  const int text = detail::textPercent;
  const int icon = detail::iconPercent;
  const double platform = detail::platformPointSize;
  const bool chosen = detail::fontChosen;

  QFont start = kept;
  start.setPointSizeF(10.0);
  QApplication::setFont(start);
  // 80 % of 10 pt, icons at 150 %, the system's font.
  mitcad::TextAndIconSize sizes = mitcad::applyTextAndIconSize(80, 150, QString());
  CHECK(sizes.textPercent == 80);
  CHECK(sizes.iconPercent == 150);
  CHECK(std::abs(QApplication::font().pointSizeF() - 8.0) < 1e-6);
  CHECK(std::abs(detail::platformPointSize - 10.0) < 1e-6);
  CHECK(mitcad::uiIconSize(18) == 27);
  CHECK(!detail::fontChosen);
  CHECK(mitcad::textAndIconSizeDescription(sizes) ==
        QStringLiteral("Text size 80%, Icon size 150%, Font the system's"));
  CHECK(mitcad::applicationFontDescription().contains(QStringLiteral(", 8 pt (Text size 80% of 10 pt)")));

  // Sizes that are not steps: 100 %; a family that is not installed leaves
  // the system's.
  QApplication::setFont(start);
  sizes = mitcad::applyTextAndIconSize(81, 300, QStringLiteral("No Such Family 1556"));
  CHECK(sizes.textPercent == 100);
  CHECK(sizes.iconPercent == 100);
  CHECK(!sizes.familyInstalled);
  CHECK(!detail::fontChosen);
  CHECK(std::abs(QApplication::font().pointSizeF() - 10.0) < 1e-6);
  CHECK(mitcad::textAndIconSizeDescription(sizes) ==
        QStringLiteral("Text size 100%, Icon size 100%, Font No Such Family 1556 (not installed; the system's)"));

  // Command panel icon size (mitcad#7665): applied beside Icon size, none for
  // a value off the steps and in settings from before it.
  const int panel = detail::panelIconPercent;
  sizes = mitcad::applyTextAndIconSize(100, 100, QString(), 150);
  CHECK(detail::panelIconPercent == 150);
  CHECK(mitcad::panelIconSize(20) == 30);
  CHECK(mitcad::uiIconSize(32) == 32);
  CHECK(mitcad::textAndIconSizeDescription(sizes).endsWith(QStringLiteral(", Command panel icon size 150%")));
  mitcad::applyTextAndIconSize(100, 150, QString(), 205);
  CHECK(detail::panelIconPercent == mitcad::kPanelIconSizeUnset);
  CHECK(mitcad::panelIconSize(20) == 30);
  {
    QTemporaryDir folder;
    QSettings settings(folder.filePath(QStringLiteral("sizes.ini")), QSettings::IniFormat);
    settings.setValue(QStringLiteral("appearance/iconSize"), 120);
    CHECK(mitcad::savedPanelIconSize(settings) == mitcad::kPanelIconSizeUnset);
    CHECK(mitcad::savePanelIconSize(settings, 150));
    CHECK(!mitcad::savePanelIconSize(settings, 150));
    CHECK(!mitcad::savePanelIconSize(settings, 151));
    // Icon size changed leaves it.
    CHECK(mitcad::saveIconSize(settings, 100));
    CHECK(mitcad::savedPanelIconSize(settings) == 150);
    // Taken back: no key.
    CHECK(mitcad::savePanelIconSize(settings, mitcad::kPanelIconSizeUnset));
    CHECK(!settings.contains(QStringLiteral("appearance/commandPanelIconSize")));
    CHECK(mitcad::savedIconSize(settings) == 100);
  }
  detail::panelIconPercent = panel;

  // An installed family at 200 %: the application font's family and 20 pt.
  const QStringList families = QFontDatabase::families();
  CHECK(!families.isEmpty());
  if (!families.isEmpty()) {
    const QString family = families.constFirst();
    QApplication::setFont(start);
    sizes = mitcad::applyTextAndIconSize(200, 80, family);
    CHECK(sizes.familyInstalled);
    CHECK(detail::fontChosen);
    CHECK(QApplication::font().family() == family);
    CHECK(std::abs(QApplication::font().pointSizeF() - 20.0) < 1e-6);
    CHECK(mitcad::uiIconSize(28) == 22);
  }

  QApplication::setFont(kept);
  detail::textPercent = text;
  detail::iconPercent = icon;
  detail::platformPointSize = platform;
  detail::fontChosen = chosen;
}

} // namespace

int uiSizesTests() {
  sizeTests();
  applyTests();
  systemTextSizeTests();
  return failures;
}
MITCAD_UNIT_TEST(uiSizesTests);
