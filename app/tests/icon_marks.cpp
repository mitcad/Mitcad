// SPDX-License-Identifier: MIT
// A mark over a shape hides it on both themes (mitcad#3474,
// docs/ui-conventions.md "A mark over a shape"): the dark theme draws the
// white (hollow) fill see-through, so the shape under a mark, a shield or a
// front card ends at the mark's outline. Inside each mark, where an edge of
// the shape under it ran before the drawings were cut, the dark drawing
// has no outline: only the mark's faint fill.
#include "UnitTests.hpp"
#include "framework/Icons.hpp"
#include <cstdio>
#include <QColor>
#include <QIcon>
#include <QImage>
#include <QPixmap>
#include <QSize>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "icon_marks.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A point inside a mark, in the 24 grid, on the edge of the shape under it
// that showed through: the shape's outline is opaque, the mark's hollow
// fill on the dark theme a tenth.
struct Inside {
  const char* icon;
  double x;
  double y;
  const char* what;
};

const Inside kInside[] = {
    {"design-policy", 15.0, 14.86, "the box's lower edge under the shield"},
    {"property-sets", 6.0, 12.0, "the back card's left edge under the front card"},
    {"design-properties", 15.8, 16.0, "the page's right edge under the information mark"},
    {"properties", 15.9, 15.0, "the body's right edge under the information mark"},
    {"feedback-region", 17.5, 10.0, "the region's corner under its handle"}, // mitcad#5573
};

constexpr int kSide = 96; // four pixels to a unit of the 24 grid

void markTests() {
  for (const Inside& inside : kInside) {
    const QImage image = themeIcon(QString::fromLatin1(inside.icon), IconBackdrop::Dark)
                             .pixmap(QSize(kSide, kSide), 1.0)
                             .toImage()
                             .convertToFormat(QImage::Format_ARGB32);
    CHECK(!image.isNull());
    if (image.isNull()) {
      continue;
    }
    const double scale = double(kSide) / 24.0;
    const int x = static_cast<int>(inside.x * scale);
    const int y = static_cast<int>(inside.y * scale);
    const int alpha = image.pixelColor(x, y).alpha();
    // An outline is opaque; the hollow fill alone is about 26 of 255.
    if (alpha >= 100) {
      std::fprintf(stderr, "%s: %s shows on the dark theme (alpha %d at %d,%d)\n", inside.icon, inside.what, alpha,
                   x, y);
      CHECK(false);
    }
  }
}

} // namespace

int iconMarkTests() {
  failures = 0;
  markTests();
  return failures;
}
MITCAD_UNIT_TEST(iconMarkTests);
