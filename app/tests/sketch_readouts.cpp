// SPDX-License-Identifier: MIT
// The 2D sketch editor's readouts at the view's lower corner (mitcad#4493,
// GitHub mitcad/Mitcad#1573): the pointer's place, the view's size and the
// solve status badge follow the app's theme, Light or Dark, whatever the
// view's background: a dark fill in Dark, a light one in Light, one text
// color for all three that keeps 4.5:1 against the fill as it is seen over
// any background, and a conflict's outline of at least 3:1. Every row
// shown is as wide as the widest, the view size's row only when shown,
// and the rows are stacked the same way in both layouts.
#include "UnitTests.hpp"
#include "framework/Theme.hpp"
#include "sketch/SketchReadouts.hpp"

#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <QColor>
#include <QPointF>
#include <QRectF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_readouts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
using namespace mitcad::sketch;

bool near(double a, double b) { return std::abs(a - b) < 1e-9; }

void themeTests() {
  const ReadoutLook light = readoutLook(false);
  const ReadoutLook dark = readoutLook(true);
  // The reported case: Dark gives a dark box with light words, Light the
  // opposite, from the theme's roles.
  CHECK(dark.fill.lightness() < 128);
  CHECK(light.fill.lightness() >= 128);
  CHECK(dark.text.lightness() >= 128);
  CHECK(light.text.lightness() < 128);
  CHECK(dark.text == themeColor(ColorRole::Text, true));
  CHECK(light.text == themeColor(ColorRole::Text, false));
  CHECK(dark.conflict == themeColor(ColorRole::ErrorBorder, true));
  CHECK(light.conflict == themeColor(ColorRole::ErrorBorder, false));
  // The fill lets the view show a little through, as before.
  CHECK(dark.fill.alpha() < 255 && dark.fill.alpha() > 200);
  // The fill as seen over any view background (black, white, middle gray,
  // and the view's background of the opposite tone: a chosen light view
  // under Dark, a dark one under Light): the words keep 4.5:1, the
  // conflict's outline 3:1.
  const QColor backgrounds[] = {QColor(0, 0, 0), QColor(255, 255, 255), QColor(128, 128, 128),
                                QColor(64, 64, 64), QColor(192, 192, 192)};
  for (const ReadoutLook& look : {light, dark}) {
    for (const QColor& under : backgrounds) {
      const QColor seen = readoutFillOver(look, under);
      CHECK(contrastRatio(look.text, seen) >= 4.5);
      CHECK(contrastRatio(look.conflict, seen) >= 3.0);
    }
  }
  // Over its own tone the fill is close to the role's color.
  const QColor overDark = readoutFillOver(dark, QColor(0, 0, 0));
  CHECK(std::abs(overDark.lightness() - themeColor(ColorRole::Surface, true).lightness()) < 8);
  // The conflict's outline is wider than the others'.
  CHECK(kReadoutConflictOutline > kReadoutOutline);
}

void widthTests() {
  // The widest row sets the width: a long sketch name's badge, or the
  // pointer's minimum, or the view's size when shown.
  CHECK(near(readoutWidth(300.0, 150.0, 200.0, true), 300.0));
  CHECK(near(readoutWidth(120.0, 150.0, 200.0, true), 200.0));
  // Show viewport size off: its row does not count.
  CHECK(near(readoutWidth(120.0, 150.0, 400.0, false), 150.0));

  // Floating: from the block's top left down, each row the same width,
  // left-aligned, the badge at the bottom.
  const ReadoutRows top = readoutRowsFromTop(QPointF(14.0, 500.0), 220.0, 22.0, true, 4.0);
  CHECK(top.pointer == QRectF(14.0, 500.0, 220.0, 22.0));
  CHECK(top.size == QRectF(14.0, 526.0, 220.0, 22.0));
  CHECK(top.badge == QRectF(14.0, 552.0, 220.0, 22.0));
  CHECK(near(top.badge.bottom(), 500.0 + 3 * 22.0 + 2 * 4.0));
  const ReadoutRows topTwo = readoutRowsFromTop(QPointF(14.0, 500.0), 220.0, 22.0, false, 4.0);
  CHECK(topTwo.size.isEmpty());
  CHECK(topTwo.badge == QRectF(14.0, 526.0, 220.0, 22.0));

  // Docked: from the badge's bottom right up, right-aligned at one width.
  const ReadoutRows bottom = readoutRowsFromBottomRight(QPointF(992.0, 700.0), 220.0, 22.0, true, 4.0);
  CHECK(bottom.badge == QRectF(772.0, 678.0, 220.0, 22.0));
  CHECK(bottom.size == QRectF(772.0, 652.0, 220.0, 22.0));
  CHECK(bottom.pointer == QRectF(772.0, 626.0, 220.0, 22.0));
  const ReadoutRows bottomTwo = readoutRowsFromBottomRight(QPointF(992.0, 700.0), 220.0, 22.0, false, 4.0);
  CHECK(bottomTwo.size.isEmpty());
  CHECK(bottomTwo.pointer == QRectF(772.0, 652.0, 220.0, 22.0));
  CHECK(near(bottomTwo.badge.right(), bottomTwo.pointer.right()));
  CHECK(near(bottomTwo.badge.left(), bottomTwo.pointer.left()));
}

} // namespace

int sketchReadoutsTests() {
  failures = 0;
  themeTests();
  widthTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchReadoutsTests);
