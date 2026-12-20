// SPDX-License-Identifier: MIT
// The pale fill of the icons on the dark theme (mitcad#5604): the top face's
// fill, which flat shapes seen from the front use too (a screen, a window, a
// speech bubble), lets the light outline and the marks drawn over it stand
// out, so that Full Screen, Toolbar Panel and the Help menu's feedback icons
// do not read as grey blocks. The faces keep the light theme's order of
// contrast with the outline. Rendered on the dark surface at the menus' 16
// px, at the toolbar panel's sizes with its thin outline, and at 48 px.
#include "UnitTests.hpp"
#include "framework/Icons.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <QColor>
#include <QIcon>
#include <QImage>
#include <QPainter>
#include <QPixmap>
#include <QSize>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "dark_icon_fill.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

double luminance(const QColor& color) {
  const auto channel = [](double v) { return v <= 0.04045 ? v / 12.92 : std::pow((v + 0.055) / 1.055, 2.4); };
  return 0.2126 * channel(color.redF()) + 0.7152 * channel(color.greenF()) + 0.0722 * channel(color.blueF());
}

double contrast(const QColor& a, const QColor& b) {
  const double la = luminance(a);
  const double lb = luminance(b);
  return (std::max(la, lb) + 0.05) / (std::min(la, lb) + 0.05);
}

// A role's colour drawn over a backdrop, at the role's opacity.
QColor over(const QColor& colour, const QColor& backdrop) {
  const double a = colour.alphaF();
  return QColor::fromRgbF(static_cast<float>(colour.redF() * a + backdrop.redF() * (1.0 - a)),
                          static_cast<float>(colour.greenF() * a + backdrop.greenF() * (1.0 - a)),
                          static_cast<float>(colour.blueF() * a + backdrop.blueF() * (1.0 - a)));
}

// The roles' colours: the top face's fill has 3:1 with the outline and the
// action on the dark theme's surfaces, and the faces keep the light theme's
// order, the top face farthest from the outline (on dark the one nearest
// the backdrop), then the pale surface and the side face. This holds for
// every icon whose source uses the fill (#c9ddf6, #e3e6ea).
void roleTests() {
  const QColor top = iconRoleColour(IconRole::TopFace, true, false);
  const QColor outline = iconRoleColour(IconRole::Outline, true, true);
  const QColor action = iconRoleColour(IconRole::Action, true, true);
  for (const ColorRole surfaceRole : {ColorRole::Surface, ColorRole::Window}) {
    const QColor surface = themeColor(surfaceRole, true);
    const QColor fill = over(top, surface);
    if (contrast(fill, outline) < 3.0 || contrast(fill, action) < 3.0) {
      std::fprintf(stderr, "the top face on %s: outline %.2f, action %.2f\n", qPrintable(surface.name()),
                   contrast(fill, outline), contrast(fill, action));
      CHECK(false);
    }
    const double hollow = luminance(over(iconRoleColour(IconRole::Hollow, true, false), surface));
    const double pale = luminance(over(iconRoleColour(IconRole::PaleSurface, true, false), surface));
    const double side = luminance(over(iconRoleColour(IconRole::SideFace, true, false), surface));
    const double far = luminance(over(iconRoleColour(IconRole::FarSide, true, false), surface));
    CHECK(hollow <= luminance(fill));
    CHECK(luminance(fill) < pale);
    CHECK(pale < side);
    CHECK(side < far);
  }
  // Light: the top face white, the pale surface and the side face darker.
  const QColor light = themeColor(ColorRole::Surface, false);
  const double lightTop = luminance(over(iconRoleColour(IconRole::TopFace, false, false), light));
  const double lightPale = luminance(over(iconRoleColour(IconRole::PaleSurface, false, false), light));
  const double lightSide = luminance(over(iconRoleColour(IconRole::SideFace, false, false), light));
  CHECK(lightTop > lightPale);
  CHECK(lightPale > lightSide);
}

struct Reported {
  const char* icon;
  bool actionMark; // a mark in the action's blue; otherwise the marks are the outline's
};

// The icons of the report: View › Toolbar Panel and Full Screen, Help ›
// Diagnostics…, Send Feedback…, Send Feedback on a Region… and MitCad on
// Discord.
const Reported kReported[] = {
    {"full-screen", true},
    {"toolbar-panel", true},
    {"feedback", true},
    {"feedback-region", true},
    {"attach-diagnostics", false},
    {"community", false},
};

struct Size {
  int pixels;
  double outlineWeight;
};

// The menus' 16, the toolbar panel's buttons (Floating 30, Docked 32) with
// the thin outline, and 48, where the strokes cover whole pixels.
const Size kSizes[] = {{16, 1.0}, {30, kThinOutlineWeight}, {32, kThinOutlineWeight}, {48, 1.0}};

// The icon drawn on the dark surface: its fill is the top face's colour over
// the surface, and the drawing shows it (not the most common colour, which
// at 48 px can be the outline's); a mark pixel is a saturated one (the
// action's blue), an outline pixel a pale one lighter than the fill. The
// strongest of each against the fill.
void renderTests() {
  const QColor surface = themeColor(ColorRole::Surface, true);
  const QColor fill = over(iconRoleColour(IconRole::TopFace, true, false), surface);
  const auto isFill = [&fill](const QColor& pixel) {
    return std::abs(pixel.red() - fill.red()) <= 4 && std::abs(pixel.green() - fill.green()) <= 4 &&
           std::abs(pixel.blue() - fill.blue()) <= 4;
  };
  for (const Reported& reported : kReported) {
    const QString name = QString::fromLatin1(reported.icon);
    for (const Size& size : kSizes) {
      const QIcon icon = themeIcon(name, IconBackdrop::Dark, size.outlineWeight);
      CHECK(!icon.isNull());
      QImage image(size.pixels, size.pixels, QImage::Format_ARGB32);
      image.fill(surface);
      {
        QPainter painter(&image);
        painter.drawPixmap(0, 0, icon.pixmap(QSize(size.pixels, size.pixels), 1.0));
      }
      int filled = 0;
      double mark = 0.0;
      double outline = 0.0;
      for (int y = 0; y < image.height(); ++y) {
        for (int x = 0; x < image.width(); ++x) {
          const QColor pixel = image.pixelColor(x, y);
          if (isFill(pixel)) {
            ++filled;
          }
          const double saturation = pixel.hsvSaturationF();
          if (saturation >= 0.35) {
            mark = std::max(mark, contrast(pixel, fill));
          } else if (saturation < 0.25 && luminance(pixel) > luminance(fill)) {
            outline = std::max(outline, contrast(pixel, fill));
          }
        }
      }
      // A mark 1.5 to 1.8 wide falls on two pixels at 16: 2:1 there, 3:1
      // where it covers a whole pixel.
      const double markWanted = size.pixels < 24 ? 2.0 : 3.0;
      // The fill shows: at least a fortieth of the icon's pixels.
      const bool shown = filled * 40 >= size.pixels * size.pixels;
      const bool fine = shown && outline >= 3.0 && (!reported.actionMark || mark >= markWanted);
      if (!fine) {
        std::fprintf(stderr, "%s at %d px: %d pixels of its fill %s, against it the outline has %.2f, the mark %.2f\n",
                     reported.icon, size.pixels, filled, qPrintable(fill.name()), outline, mark);
        CHECK(fine);
      }
    }
  }
}

} // namespace

int darkIconFillTests() {
  failures = 0;
  roleTests();
  renderTests();
  return failures;
}
MITCAD_UNIT_TEST(darkIconFillTests);
