// SPDX-License-Identifier: MIT
// The 3D view's viewport at a fractional display scale (mitcad#2975, GitHub
// mitcad/Mitcad#979): qtPaintViewport, qtViewFramebuffer, fittedViewport and
// viewportFitLine in view/ViewViewport.hpp, which OcctViewer::paintView uses
// before OCCT wraps Qt's framebuffer.
#include "UnitTests.hpp"
#include "view/ViewViewport.hpp"

#include <cstdio>

namespace {

int failures = 0;

// A failed check names its file and line, then what was expected.
void check(bool condition, const char* message, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_viewport.cpp:%d: check failed: %s\n", line, message);
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

} // namespace

int viewViewportTests() {
  using namespace mitcad;
  failures = 0;

  // The reported window (1520 x 777 at 125 %): both 1900 x 971, nothing
  // to fit.
  CHECK(qtPaintViewport(QSize(1520, 777), 1.25) == QSize(1900, 971), "Qt's viewport of the reported window");
  CHECK(qtViewFramebuffer(QSize(1520, 777), 1.25) == QSize(1900, 971), "Qt's framebuffer of the reported window");
  CHECK(!fittedViewport(QSize(1900, 971), QSize(1900, 971)).has_value(), "equal sizes keep Qt's viewport");

  // 1522 x 779 at 125 %: 1902.5 x 973.75, cut to 1902 x 973, rounded to
  // 1903 x 974: a pixel short on each side.
  const QSize viewport = qtPaintViewport(QSize(1522, 779), 1.25);
  const QSize framebuffer = qtViewFramebuffer(QSize(1522, 779), 1.25);
  CHECK(viewport == QSize(1902, 973), "Qt's viewport is cut to whole pixels");
  CHECK(framebuffer == QSize(1903, 974), "Qt's framebuffer is rounded");
  const std::optional<QSize> fitted = fittedViewport(viewport, framebuffer);
  CHECK(fitted.has_value() && *fitted == QSize(1903, 974), "the viewport takes the framebuffer's size");

  // Every width at 125 %, 150 % and 175 %: the viewport is never more than
  // a pixel short, and fitting it gives the framebuffer's size.
  for (const qreal ratio : {1.25, 1.5, 1.75}) {
    for (int width = 1; width <= 4000; ++width) {
      const QSize given = qtPaintViewport(QSize(width, 600), ratio);
      const QSize made = qtViewFramebuffer(QSize(width, 600), ratio);
      const QSize drawn = fittedViewport(given, made).value_or(given);
      if (drawn != made) {
        CHECK(false, "a fractional scale's viewport fits the framebuffer");
        break;
      }
    }
  }

  // Integer scales agree already.
  CHECK(!fittedViewport(qtPaintViewport(QSize(1521, 777), 2.0), qtViewFramebuffer(QSize(1521, 777), 2.0)).has_value(),
        "an integer scale needs no fit");

  // More than a rounding, or an unknown framebuffer: Qt's viewport stays.
  CHECK(!fittedViewport(QSize(1900, 971), QSize(1910, 971)).has_value(), "a ten-pixel difference is not a rounding");
  CHECK(!fittedViewport(QSize(1900, 971), QSize(1901, 969)).has_value(), "two pixels on one side are not a rounding");
  CHECK(!fittedViewport(QSize(1900, 971), QSize()).has_value(), "an unknown framebuffer keeps Qt's viewport");
  CHECK(!fittedViewport(QSize(1900, 971), QSize(0, 971)).has_value(), "an empty framebuffer keeps Qt's viewport");

  CHECK(viewportFitLine(QSize(1902, 973), QSize(1903, 974), 1.25) ==
            QStringLiteral("View viewport: Qt's 1902x973 set to the framebuffer's 1903x974 (scale 1.25)"),
        "the log line names both sizes and the scale");
  return failures;
}
MITCAD_UNIT_TEST(viewViewportTests);
