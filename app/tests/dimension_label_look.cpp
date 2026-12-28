// SPDX-License-Identifier: MIT
// A placed sketch dimension's label (mitcad#6956, GitHub mitcad/Mitcad#1991):
// light exactly as it always was; dark (Dark value fields on a dark view, on
// a dark view) the Surface and Text roles' dark values, opaque. In every
// state (plain, driven, inactive, conflicting, and each of them selected or
// hovered) the dark text is at least 4.5:1 against its box, also with a
// selection color of the user's that is dark itself, and no two states look
// alike.
#include "UnitTests.hpp"
#include "sketch/DimensionLabelLook.hpp"

#include <cstddef>
#include <cstdio>
#include <vector>

#include <QColor>

#include "framework/Theme.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "dimension_label_look.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int dimensionLabelLookTests() {
  using mitcad::ColorRole;
  using mitcad::contrastRatio;
  using mitcad::themeColor;
  using mitcad::viewColor;
  using mitcad::sketch::DimensionLabelLook;
  using mitcad::sketch::dimensionLabelLook;
  using mitcad::sketch::DimensionLabelState;
  using mitcad::sketch::kDimensionTextContrast;

  const QColor plain = viewColor(ColorRole::SketchDimension, false);
  const QColor driven = viewColor(ColorRole::SketchDriven, false);
  const QColor inactive = viewColor(ColorRole::SketchInactive, false);
  const QColor conflict = themeColor(ColorRole::ErrorBorder, false);
  const QColor selected = viewColor(ColorRole::Select, false);
  const QColor hovered = viewColor(ColorRole::Hover, false);
  DimensionLabelState isDriven;
  isDriven.driven = true;
  DimensionLabelState isInactive;
  isInactive.inactive = true;
  DimensionLabelState isConflicting;
  isConflicting.conflicting = true;
  DimensionLabelState isMarked;
  isMarked.marked = true;

  // Light: the text in the colour given, on the light surface nearly
  // opaque, an inactive one's on pink; the frame a lighter shade.
  QColor lightBox = viewColor(ColorRole::Surface, false);
  lightBox.setAlpha(235);
  for (const DimensionLabelState& state : {DimensionLabelState(), isDriven, isConflicting, isMarked}) {
    const DimensionLabelLook look = dimensionLabelLook(plain, state, false);
    CHECK(look.text == plain);
    CHECK(look.box == lightBox);
    CHECK(look.frame == plain.lighter(state.driven ? 130 : 160));
  }
  CHECK(dimensionLabelLook(inactive, isInactive, false).text == inactive);
  CHECK(dimensionLabelLook(inactive, isInactive, false).box == viewColor(ColorRole::SketchInactiveFill, false));

  // Dark: the value fields' surface and text.
  const DimensionLabelLook dark = dimensionLabelLook(plain, {}, true);
  CHECK(dark.box == viewColor(ColorRole::Surface, true));
  CHECK(dark.text == viewColor(ColorRole::Text, true));
  const DimensionLabelLook darkConflict = dimensionLabelLook(conflict, isConflicting, true);
  CHECK(darkConflict.box == themeColor(ColorRole::ErrorFill, true));
  CHECK(darkConflict.frame == themeColor(ColorRole::ErrorBorder, true));

  // Every state: opaque, a dark box, readable, and none like another.
  const std::vector<DimensionLabelLook> looks{
      dark,
      dimensionLabelLook(driven, isDriven, true),
      dimensionLabelLook(inactive, isInactive, true),
      darkConflict,
      dimensionLabelLook(selected, isMarked, true),
      dimensionLabelLook(hovered, isMarked, true),
  };
  for (std::size_t i = 0; i < looks.size(); ++i) {
    CHECK(looks[i].box.alpha() == 255);
    CHECK(looks[i].box.lightnessF() < 0.35);
    CHECK(contrastRatio(looks[i].text, looks[i].box) >= kDimensionTextContrast);
    CHECK(looks[i].frame != looks[i].box);
    for (std::size_t j = i + 1; j < looks.size(); ++j) {
      CHECK(looks[i].text != looks[j].text);
    }
  }

  // A mark over any other state: its own colour, readable there too.
  for (const QColor& mark : {selected, hovered, QColor(0, 0, 0), QColor(0, 0, 160), QColor(255, 255, 255)}) {
    for (DimensionLabelState state : {DimensionLabelState(), isDriven, isInactive, isConflicting}) {
      state.marked = true;
      const DimensionLabelLook look = dimensionLabelLook(mark, state, true);
      CHECK(contrastRatio(look.text, look.box) >= kDimensionTextContrast);
      CHECK(look.box != themeColor(ColorRole::ErrorFill, true));
    }
  }
  // One that reads as it is stays as it is.
  CHECK(dimensionLabelLook(QColor(255, 200, 0), isMarked, true).text == QColor(255, 200, 0));

  if (failures == 0) {
    std::printf("dimension label look: ok\n");
  }
  return failures;
}

MITCAD_UNIT_TEST(dimensionLabelLookTests);
