// SPDX-License-Identifier: MIT
// The player of the CNC simulation (cam/CamPlayerDock.hpp, mitcad#7257): its
// transport buttons show icons of app/icons at Icon size and no text, each
// with its name; Play's icon and name change to Pause's while the program
// plays; the tooltips name the keys as the system does; the rows' margins
// and spacing are on the 4 px grid.
#include "UnitTests.hpp"
#include "cam/CamPlayerDock.hpp"
#include "framework/Icons.hpp"
#include "framework/KeyNames.hpp"
#include "framework/UiSizes.hpp"

#include <cstdio>

#include <QHBoxLayout>
#include <QIcon>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QLayout>
#include <QMargins>
#include <QSize>
#include <QString>
#include <QToolButton>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_player_buttons.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// The button draws the icon of app/icons with this name, alone.
bool draws(const QToolButton* button, const char* name) {
  const auto picture = [](const QIcon& icon) {
    return icon.pixmap(QSize(48, 48), 1.0).toImage().convertToFormat(QImage::Format_ARGB32);
  };
  const QIcon wanted = themeIcon(QString::fromLatin1(name));
  return !wanted.isNull() && !button->icon().isNull() && button->toolButtonStyle() == Qt::ToolButtonIconOnly &&
         picture(button->icon()) == picture(wanted);
}

// The transport from left to right; `key` 0: none of its own.
struct Button {
  const char* object;
  const char* icon;
  const char* name;
  const char* tooltip; // %1 the key's name
  Qt::Key key;
};
const Button kButtons[] = {
    {"camPlayerStart", "player-to-start", "To the Start", "To the start (%1)", Qt::Key_Home},
    {"camPlayerPreviousToolChange", "player-previous-tool-change", "Previous Tool Change",
     "To the tool change before", Qt::Key(0)},
    {"camPlayerPreviousOperation", "player-previous-operation", "Previous Operation",
     "To the operation's start, or the one before (%1)", Qt::Key_PageUp},
    {"camPlayerPreviousMove", "player-step-back", "Previous Move", "To the move's start, or the one before (%1)",
     Qt::Key_Left},
    {"camPlayerPlay", "render-resume", "Play", "Plays the program, or stops it (%1)", Qt::Key_Space},
    {"camPlayerNextMove", "player-step-on", "Next Move", "To the next move (%1)", Qt::Key_Right},
    {"camPlayerNextOperation", "player-next-operation", "Next Operation", "To the next operation (%1)",
     Qt::Key_PageDown},
    {"camPlayerNextToolChange", "player-next-tool-change", "Next Tool Change", "To the next tool change", Qt::Key(0)},
    {"camPlayerEnd", "player-to-end", "To the End", "To the end (%1)", Qt::Key_End},
    {"camPlayerPreviousProblem", "player-previous-problem", "Previous Problem", "To the problem before", Qt::Key(0)},
    {"camPlayerNextProblem", "player-next-problem", "Next Problem", "To the next problem", Qt::Key(0)},
};

void buttonTests() {
  CamPlayerDock dock;
  for (const Button& wanted : kButtons) {
    const auto* button = dock.findChild<QToolButton*>(QString::fromLatin1(wanted.object));
    if (button == nullptr || !draws(button, wanted.icon)) {
      std::fprintf(stderr, "%s does not show the icon %s alone\n", wanted.object, wanted.icon);
      CHECK(false);
      continue;
    }
    CHECK(button->iconSize() == uiIconSize(16, 16));
    CHECK(button->text() == QString::fromLatin1(wanted.name));
    QString tooltip = QString::fromLatin1(wanted.tooltip);
    if (wanted.key != Qt::Key(0)) {
      tooltip = tooltip.arg(nativeKeyText(wanted.key));
    }
    if (button->toolTip() != tooltip) {
      std::fprintf(stderr, "%s: \"%s\", expected \"%s\"\n", wanted.object, qPrintable(button->toolTip()),
                   qPrintable(tooltip));
      CHECK(false);
    }
  }
}

void playTests() {
  CamPlayerDock dock;
  auto* play = dock.findChild<QToolButton*>(QStringLiteral("camPlayerPlay"));
  CHECK(play != nullptr);
  if (play == nullptr) {
    return;
  }
  // One line of 6 s.
  const QJsonObject operation{
      {QStringLiteral("id"), 2},
      {QStringLiteral("name"), QStringLiteral("Contour 1")},
      {QStringLiteral("tool"),
       QJsonObject{{QStringLiteral("number"), 1}, {QStringLiteral("name"), QStringLiteral("6 mm end mill")}}},
      {QStringLiteral("spindle_rpm"), 9000},
      {QStringLiteral("start"), 0.0},
      {QStringLiteral("moves"), QJsonArray{QJsonArray{0.0, 6.0, QStringLiteral("line"), 600, 60, 0, -2}}}};
  dock.setTimeline(cam::PlayerTimeline::of(QJsonObject{{QStringLiteral("total"), 6.0},
                                                       {QStringLiteral("tool_changes"), 0},
                                                       {QStringLiteral("operator_stops"), 0},
                                                       {QStringLiteral("operations"), QJsonArray{operation}},
                                                       {QStringLiteral("events"), QJsonArray()}}),
                   QStringLiteral("Setup 1"));
  play->click();
  CHECK(dock.playing());
  CHECK(draws(play, "render-pause"));
  CHECK(play->text() == QStringLiteral("Pause"));
  play->click();
  CHECK(!dock.playing());
  CHECK(draws(play, "render-resume"));
  CHECK(play->text() == QStringLiteral("Play"));
}

void spacingTests() {
  const CamPlayerDock dock;
  const QLayout* rows = dock.widget()->layout();
  const QMargins margins = rows->contentsMargins();
  for (const int gap : {margins.left(), margins.top(), margins.right(), margins.bottom(), rows->spacing()}) {
    CHECK(gap > 0 && gap % 4 == 0);
  }
  // The transport's row and the readouts'.
  int found = 0;
  for (int i = 0; i < rows->count(); ++i) {
    if (const auto* row = qobject_cast<const QHBoxLayout*>(rows->itemAt(i)->layout()); row != nullptr) {
      ++found;
      CHECK(row->spacing() > 0 && row->spacing() % 4 == 0);
    }
  }
  CHECK(found == 2);
}

// At another Icon size the icons follow it.
void iconSizeTests() {
  const int before = ui_sizes_detail::iconPercent;
  ui_sizes_detail::iconPercent = 150;
  {
    const CamPlayerDock dock;
    for (const Button& wanted : kButtons) {
      const auto* button = dock.findChild<QToolButton*>(QString::fromLatin1(wanted.object));
      CHECK(button != nullptr && button->iconSize() == QSize(24, 24));
    }
  }
  ui_sizes_detail::iconPercent = before;
}

} // namespace

int camPlayerButtonsTests() {
  failures = 0;
  buttonTests();
  playTests();
  spacingTests();
  iconSizeTests();
  return failures;
}
MITCAD_UNIT_TEST(camPlayerButtonsTests);
