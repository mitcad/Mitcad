// SPDX-License-Identifier: MIT
// A command input's hover in the 3D view (mitcad#3180, GitHub
// mitcad/Mitcad#1101): the input's colour (lighter, as CommandSession draws
// it) where it is at least 3:1 against the hovered object's own colour, else
// the view's Hover, else Hover darker or lighter just far enough. Sweep's
// Path (Input2) over a Helix Curve and Revolve's Axis (Input2) over a
// construction axis are the datums' orange under an orange: about 1:1.
#include "UnitTests.hpp"
#include "framework/Theme.hpp"

#include <cstdio>

#include <QColor>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "hover_contrast.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// The input's hover as CommandSession::activateInput sets it.
QColor inputHover(int index, bool dark = false) { return commandInputColor(index, dark).lighter(130); }

void datumOrangeTests() {
  const QColor hover = viewColor(ColorRole::Hover, false);
  const QColor axis = viewColor(ColorRole::DatumAxis, false);
  // The case reported: the second input's hover is no hover on the orange.
  CHECK(contrastRatio(inputHover(1), axis) < kHoverContrast);
  const QColor shown = readableHoverColor(inputHover(1), axis, hover);
  CHECK(shown.rgb() != inputHover(1).rgb());
  CHECK(contrastRatio(shown, axis) >= kHoverContrast);
  // Hover itself is under 3:1 on the orange: darker, in Hover's hue.
  CHECK(contrastRatio(hover, axis) < kHoverContrast);
  CHECK(shown.lightness() < hover.lightness());
  CHECK(qAbs(shown.hsvHue() - hover.hsvHue()) <= 2);
}

void keptTests() {
  const QColor hover = viewColor(ColorRole::Hover, false);
  // Readable already: the input's own colour.
  const QColor dark = hover.darker(600);
  CHECK(contrastRatio(inputHover(1), dark) >= kHoverContrast);
  CHECK(readableHoverColor(inputHover(1), dark, hover).rgb() == inputHover(1).rgb());
  // The input's not, Hover's is: Hover.
  CHECK(contrastRatio(hover, dark) >= kHoverContrast);
  CHECK(readableHoverColor(dark, dark, hover).rgb() == hover.rgb());
  // On a dark object Hover is under 3:1 against: lighter.
  const QColor dim = hover.darker(150);
  CHECK(contrastRatio(hover, dim) < kHoverContrast);
  const QColor lighter = readableHoverColor(dim, dim, hover);
  CHECK(contrastRatio(lighter, dim) >= kHoverContrast);
  CHECK(lighter.lightness() > hover.lightness());
}

void everyInputTests() {
  // Every input over the datums and the sketch curves in the view, on a
  // light and a dark background: at least 3:1.
  const ColorRole objects[] = {ColorRole::DatumAxis,          ColorRole::DatumPlane,      ColorRole::SketchFree,
                               ColorRole::SketchConstruction, ColorRole::SketchProjected, ColorRole::SketchAxis,
                               ColorRole::AxisX,              ColorRole::AxisY,           ColorRole::AxisZ};
  for (const bool dark : {false, true}) {
    const QColor hover = viewColor(ColorRole::Hover, dark);
    for (const ColorRole object : objects) {
      const QColor resting = viewColor(object, dark);
      for (int input = 0; input < kCommandInputPaletteSize; ++input) {
        const QColor wanted = inputHover(input, dark);
        const QColor shown = readableHoverColor(wanted, resting, hover);
        if (contrastRatio(shown, resting) < kHoverContrast) {
          std::fprintf(stderr, "hover_contrast.cpp: input %d over %s (%s): %.2f:1\n", input + 1,
                       qPrintable(colorRoleName(object)), dark ? "dark" : "light", contrastRatio(shown, resting));
          ++failures;
        }
        // The input's colour where it is readable.
        if (contrastRatio(wanted, resting) >= kHoverContrast) {
          CHECK(shown.rgb() == wanted.rgb());
        }
      }
    }
  }
}

// What Delete takes away (mitcad#8152): its outline over a copper, a red, a
// white and a black body, and over one in the red itself.
void takenAwayTests() {
  const QColor bodies[] = {QColor(0xc0, 0x6c, 0x3e), QColor(0xc0, 0x20, 0x20), QColor(Qt::white), QColor(Qt::black),
                           viewColor(ColorRole::PreviewRemove, false)};
  for (const bool dark : {false, true}) {
    const QColor red = viewColor(ColorRole::PreviewRemove, dark);
    for (const QColor& body : bodies) {
      const QColor outline = takenAwayOutline(body, dark);
      if (contrastRatio(outline, body) < kHoverContrast) {
        std::fprintf(stderr, "hover_contrast.cpp: outline %s over %s: %.2f:1\n", qPrintable(outline.name()),
                     qPrintable(body.name()), contrastRatio(outline, body));
        ++failures;
      }
      // Still the red: its hue, unless it had to go up to white.
      CHECK(outline.hsvSaturation() == 0 || qAbs(outline.hsvHue() - red.hsvHue()) <= 2);
    }
  }
}

} // namespace

int hoverContrastTests() {
  failures = 0;
  datumOrangeTests();
  keptTests();
  everyInputTests();
  takenAwayTests();
  return failures;
}
MITCAD_UNIT_TEST(hoverContrastTests);
