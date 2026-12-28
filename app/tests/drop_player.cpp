// SPDX-License-Identifier: MIT
// The player of a drop study's motion (simulate/DropPlayerDock.hpp,
// mitcad#7256): its buttons show icons of app/icons at Icon size and no text,
// each with its name; Play's icon and name change to Pause's while the motion
// plays; the tooltips name the keys as the system does; the row's margins and
// spacing are on the 4 px grid.
#include "UnitTests.hpp"
#include "framework/Icons.hpp"
#include "framework/UiSizes.hpp"
#include "simulate/DropPlayerDock.hpp"

#include <cstdio>
#include <vector>

#include <QIcon>
#include <QImage>
#include <QKeySequence>
#include <QLayout>
#include <QMargins>
#include <QSize>
#include <QSlider>
#include <QString>
#include <QToolButton>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drop_player.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QString native(Qt::Key key) { return QKeySequence(key).toString(QKeySequence::NativeText); }

// The button draws the icon of app/icons with this name, alone.
bool draws(const QToolButton* button, const char* name) {
  const auto picture = [](const QIcon& icon) {
    return icon.pixmap(QSize(48, 48), 1.0).toImage().convertToFormat(QImage::Format_ARGB32);
  };
  const QIcon wanted = themeIcon(QString::fromLatin1(name));
  return !wanted.isNull() && !button->icon().isNull() && button->toolButtonStyle() == Qt::ToolButtonIconOnly &&
         picture(button->icon()) == picture(wanted);
}

void playerTests() {
  DropPlayerDock dock;
  dock.setMoments(QStringLiteral("DropTest1"), {0.0, 1e-4, 2e-4, 3e-4}, 3e-4, 0);
  auto* start = dock.findChild<QToolButton*>(QStringLiteral("dropPlayerStart"));
  auto* play = dock.findChild<QToolButton*>(QStringLiteral("dropPlayerPlay"));
  auto* end = dock.findChild<QToolButton*>(QStringLiteral("dropPlayerEnd"));
  auto* slider = dock.findChild<QSlider*>(QStringLiteral("dropPlayerSlider"));
  CHECK(start != nullptr && play != nullptr && end != nullptr && slider != nullptr);
  if (start == nullptr || play == nullptr || end == nullptr || slider == nullptr) {
    return;
  }
  CHECK(draws(start, "player-to-start"));
  CHECK(draws(play, "render-resume"));
  CHECK(draws(end, "player-to-end"));
  for (const QToolButton* button : {start, play, end}) {
    CHECK(button->iconSize() == uiIconSize(16, 16));
  }
  CHECK(start->text().isEmpty() && start->accessibleName() == QStringLiteral("To the start"));
  CHECK(end->text().isEmpty() && end->accessibleName() == QStringLiteral("To the end"));
  CHECK(play->text() == QStringLiteral("Play"));
  CHECK(start->toolTip() == QStringLiteral("To the start (%1)").arg(native(Qt::Key_Home)));
  CHECK(end->toolTip() == QStringLiteral("To the end (%1)").arg(native(Qt::Key_End)));
  CHECK(play->toolTip() ==
        QStringLiteral("Plays the motion slowed down, or pauses it (%1)").arg(native(Qt::Key_Space)));
  CHECK(slider->toolTip() == QStringLiteral("The moment shown; %1 and %2 go to the one before and after")
                                 .arg(native(Qt::Key_Left), native(Qt::Key_Right)));

  play->click();
  CHECK(dock.playing());
  CHECK(draws(play, "render-pause"));
  CHECK(play->text() == QStringLiteral("Pause"));
  play->click();
  CHECK(!dock.playing());
  CHECK(draws(play, "render-resume"));
  CHECK(play->text() == QStringLiteral("Play"));

  const QLayout* row = dock.widget()->layout();
  const QMargins margins = row->contentsMargins();
  for (const int gap : {margins.left(), margins.top(), margins.right(), margins.bottom(), row->spacing()}) {
    CHECK(gap > 0 && gap % 4 == 0);
  }
}

// At another Icon size the icons follow it.
void iconSizeTests() {
  const int before = ui_sizes_detail::iconPercent;
  ui_sizes_detail::iconPercent = 150;
  {
    DropPlayerDock dock;
    for (const char* name : {"dropPlayerStart", "dropPlayerPlay", "dropPlayerEnd"}) {
      const auto* button = dock.findChild<QToolButton*>(QString::fromLatin1(name));
      CHECK(button != nullptr && button->iconSize() == QSize(24, 24));
    }
  }
  ui_sizes_detail::iconPercent = before;
}

} // namespace

int dropPlayerTests() {
  failures = 0;
  playerTests();
  iconSizeTests();
  return failures;
}
MITCAD_UNIT_TEST(dropPlayerTests);
