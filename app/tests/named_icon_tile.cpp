// SPDX-License-Identifier: MIT
// A choice's options as tiles with their names under their icons
// (mitcad#7161, InputDef::choiceNames: Piping's Joint and Shape): the tiles
// of a row are of one size, wide enough for the longest name; the arrow
// keys go to the next tile, Enter stays the panel's; an option's name is
// its text. On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "framework/NamedIconTile.hpp"

#include <QCoreApplication>
#include <QEvent>
#include <QFont>
#include <QFontMetrics>
#include <QKeyEvent>
#include <QString>
#include <QStringList>

#include <cstdio>
#include <memory>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "named_icon_tile.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::NamedIconTile;

// Whether the tile took the key.
bool press(NamedIconTile& tile, int key, Qt::KeyboardModifiers held = Qt::NoModifier) {
  QKeyEvent event(QEvent::KeyPress, key, held);
  QCoreApplication::sendEvent(&tile, &event);
  return event.isAccepted();
}

} // namespace

int namedIconTileTests() {
  const QStringList names{QStringLiteral("Pipe"), QStringLiteral("Elbow 90"), QStringLiteral("Compression")};
  std::vector<int> steps;
  std::vector<std::unique_ptr<NamedIconTile>> tiles;
  for (const QString& name : names) {
    tiles.push_back(
        std::make_unique<NamedIconTile>(QStringLiteral("mount"), name, names, [&steps](int by) { steps.push_back(by); }));
  }
  // One size, the longest name whole, at a larger text size too.
  for (const int points : {10, 18}) {
    for (const auto& tile : tiles) {
      QFont font = tile->font();
      font.setPointSize(points);
      tile->setFont(font);
    }
    for (const auto& tile : tiles) {
      CHECK(tile->sizeHint() == tiles.front()->sizeHint());
      CHECK(tile->sizeHint().width() >= tile->fontMetrics().horizontalAdvance(names.last()));
      CHECK(tile->minimumSizeHint() == tile->sizeHint());
    }
  }
  CHECK(tiles.at(1)->text() == QStringLiteral("Elbow 90"));
  CHECK(tiles.at(1)->isCheckable());

  // The arrow keys step; with a modifier, and Enter, they are not its keys.
  NamedIconTile& tile = *tiles.at(1);
  CHECK(press(tile, Qt::Key_Right));
  CHECK(press(tile, Qt::Key_Down));
  CHECK(press(tile, Qt::Key_Left));
  CHECK(press(tile, Qt::Key_Up, Qt::KeypadModifier));
  CHECK((steps == std::vector<int>{1, 1, -1, -1}));
  tile.setLayoutDirection(Qt::RightToLeft);
  CHECK(press(tile, Qt::Key_Right));
  CHECK(steps.back() == -1);
  CHECK(!press(tile, Qt::Key_Return));
  CHECK(!press(tile, Qt::Key_Enter));
  press(tile, Qt::Key_Right, Qt::ControlModifier);
  CHECK(steps.size() == 5);
  return failures;
}
MITCAD_UNIT_TEST(namedIconTileTests);
