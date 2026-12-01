// SPDX-License-Identifier: MIT
// The sketch features' icons stand apart in the timeline and the History
// list (mitcad#2785, GitHub mitcad/Mitcad#715): a 2D sketch is a flat sheet
// seen face on with a drawn contour, a 3D sketch a route out of a plane in
// depth, both in the sketches' own violet. The violet is apart from the
// solids' and the action's blue, the construction amber, the status hues and
// the search's teal and reads on both themes; the solid features keep none
// of it; and with the colours muted (the disabled drawing, one colour) the
// sketches' outlines still differ from Extrude's, Hole's and Shell's at the
// timeline's size with its thin outline and at the History list's.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "framework/Icons.hpp"
#include "framework/Theme.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <QColor>
#include <QFile>
#include <QIcon>
#include <QImage>
#include <QPixmap>
#include <QRegularExpression>
#include <QSize>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_feature_icon.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// The icons of the sketch features and their Browser variants.
const char* const kSketchIcons[] = {"sketch", "sketch-locked", "sketch-3d", "sketch-3d-locked", "finish-sketch"};

// Solid features of a long timeline, which keep the blue family.
const char* const kSolidIcons[] = {"extrude", "hole",  "shell",  "revolve", "fillet",
                                   "chamfer", "draft", "thread", "mirror",  "press-pull"};

QByteArray iconSource(const QString& name) {
  QFile file(QStringLiteral(":/icons/%1.svg").arg(name));
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

// True when the source draws anything in the sketches' accent.
bool hasSketchAccent(const QString& name) {
  static const QRegularExpression hex(QStringLiteral("#[0-9a-fA-F]{6}\\b"));
  QRegularExpressionMatchIterator matches = hex.globalMatch(QString::fromUtf8(iconSource(name)));
  while (matches.hasNext()) {
    if (iconRole(QColor(matches.next().captured())) == IconRole::SketchAccent) {
      return true;
    }
  }
  return false;
}

double luminance(const QColor& color) {
  const auto channel = [](double v) { return v <= 0.04045 ? v / 12.92 : std::pow((v + 0.055) / 1.055, 2.4); };
  return 0.2126 * channel(color.redF()) + 0.7152 * channel(color.greenF()) + 0.0722 * channel(color.blueF());
}

double contrast(const QColor& a, const QColor& b) {
  const double la = luminance(a);
  const double lb = luminance(b);
  return (std::max(la, lb) + 0.05) / (std::min(la, lb) + 0.05);
}

// The distance of two hues in degrees, 0 to 180.
double hueDistance(const QColor& a, const QColor& b) {
  const double d = std::abs(a.hslHueF() - b.hslHueF()) * 360.0;
  return std::min(d, 360.0 - d);
}

QImage render(const QString& name, IconBackdrop backdrop, int size, double weight, QIcon::Mode mode) {
  return themeIcon(name, backdrop, weight)
      .pixmap(QSize(size, size), 1.0, mode)
      .toImage()
      .convertToFormat(QImage::Format_ARGB32);
}

// The drawn pixels of an image: at least half its most opaque pixel's alpha,
// so that a pale fill under the line work does not count.
std::vector<bool> drawn(const QImage& image) {
  int most = 0;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      most = std::max(most, image.pixelColor(x, y).alpha());
    }
  }
  std::vector<bool> mask;
  mask.reserve(static_cast<std::size_t>(image.width() * image.height()));
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      const int alpha = image.pixelColor(x, y).alpha();
      mask.push_back(alpha > 0 && 2 * alpha >= most);
    }
  }
  return mask;
}

// How much two drawings cover the same pixels: the shared drawn pixels over
// the pixels either draws (1: the same outline, 0: nothing in common).
double sameOutline(const std::vector<bool>& a, const std::vector<bool>& b) {
  int both = 0;
  int either = 0;
  for (std::size_t i = 0; i < a.size() && i < b.size(); ++i) {
    both += (a[i] && b[i]) ? 1 : 0;
    either += (a[i] || b[i]) ? 1 : 0;
  }
  return either == 0 ? 1.0 : double(both) / double(either);
}

// The opaque pixels of an image close to a colour.
int pixelsNear(const QImage& image, const QColor& colour) {
  int count = 0;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      const QColor pixel = image.pixelColor(x, y);
      const bool alike = pixel.alpha() >= 250 && std::abs(pixel.red() - colour.red()) <= 30 &&
                         std::abs(pixel.green() - colour.green()) <= 30 &&
                         std::abs(pixel.blue() - colour.blue()) <= 30;
      count += alike ? 1 : 0;
    }
  }
  return count;
}

// The timeline strip and the History list both take the sketches' icons
// from the one feature-icon mapping.
void mappingTests() {
  CHECK(featureIcon(QStringLiteral("sketch")) == QStringLiteral("sketch"));
  CHECK(featureIcon(QStringLiteral("spatial_sketch")) == QStringLiteral("sketch-3d"));
  CHECK(featureIcon(QStringLiteral("extrude")) == QStringLiteral("extrude"));
  CHECK(featureIcon(QStringLiteral("hole")) == QStringLiteral("hole"));
  CHECK(featureIcon(QStringLiteral("shell")) == QStringLiteral("shell"));
}

// The sketches carry the accent, the solid features none of it.
void accentUseTests() {
  for (const char* name : kSketchIcons) {
    if (!hasSketchAccent(QString::fromLatin1(name))) {
      std::fprintf(stderr, "%s: no sketch accent\n", name);
      CHECK(false);
    }
  }
  for (const char* name : kSolidIcons) {
    CHECK(!iconSource(QString::fromLatin1(name)).isEmpty());
    if (hasSketchAccent(QString::fromLatin1(name))) {
      std::fprintf(stderr, "%s: a solid feature in the sketch accent\n", name);
      CHECK(false);
    }
  }
}

// The accent on both themes: its own hue, readable on the surfaces the
// icons stand on and under the hovered row's or cell's fill.
void accentColourTests() {
  for (const bool dark : {false, true}) {
    const QColor accent = iconRoleColour(IconRole::SketchAccent, dark, true);
    CHECK(accent.alphaF() > 0.99f);
    // The sheet is a tint of it, paler than its line work.
    const QColor sheet = iconRoleColour(IconRole::SketchAccent, dark, false);
    CHECK((sheet.rgb() & 0xffffff) == (accent.rgb() & 0xffffff));
    CHECK(sheet.alphaF() > 0.05f && sheet.alphaF() < 0.5f);
    const QColor others[] = {
        iconRoleColour(IconRole::Action, dark, true),  iconRoleColour(IconRole::Sketch, dark, true),
        iconRoleColour(IconRole::ConstructionLine, dark, true), themeColor(ColorRole::Select, dark),
        themeColor(ColorRole::ErrorBorder, dark),      themeColor(ColorRole::WarningBadge, dark),
        themeColor(ColorRole::SuccessBadge, dark),     themeColor(ColorRole::SearchMatch, dark),
    };
    for (const QColor& other : others) {
      if (hueDistance(accent, other) < 45.0) {
        std::fprintf(stderr, "%s: the sketch accent %s is close to %s\n", dark ? "dark" : "light",
                     qPrintable(accent.name()), qPrintable(other.name()));
        CHECK(false);
      }
    }
    const QColor surfaces[] = {dark ? QColor(0x2a, 0x2b, 0x2f) : QColor(Qt::white),
                               dark ? QColor(0x2a, 0x2b, 0x2f) : QColor(0xf3, 0xf3, 0xf5),
                               themeColor(ColorRole::HoverFill, dark)};
    for (const QColor& surface : surfaces) {
      if (contrast(accent, surface) < 3.0) {
        std::fprintf(stderr, "%s: the sketch accent %s has %.2f:1 on %s\n", dark ? "dark" : "light",
                     qPrintable(accent.name()), contrast(accent, surface), qPrintable(surface.name()));
        CHECK(false);
      }
    }
    // Drawn in the timeline: the sketches show the accent, the solid
    // features do not.
    const IconBackdrop backdrop = dark ? IconBackdrop::Dark : IconBackdrop::Light;
    for (const char* name : {"sketch", "sketch-3d"}) {
      CHECK(pixelsNear(render(QString::fromLatin1(name), backdrop, 24, kThinOutlineWeight, QIcon::Normal), accent) >=
            4);
    }
    for (const char* name : {"extrude", "hole", "shell"}) {
      CHECK(pixelsNear(render(QString::fromLatin1(name), backdrop, 24, kThinOutlineWeight, QIcon::Normal), accent) ==
            0);
    }
  }
}

// With the colours muted, the outlines tell them apart: at the timeline's
// 24 with the thin outline and at the History list's and the Browser's 16,
// on both themes.
void mutedOutlineTests() {
  struct Size {
    int side;
    double weight;
  };
  for (const Size size : {Size{24, kThinOutlineWeight}, Size{16, 1.0}}) {
    for (const IconBackdrop backdrop : {IconBackdrop::Light, IconBackdrop::Dark}) {
      const auto mask = [&](const char* name) {
        return drawn(render(QString::fromLatin1(name), backdrop, size.side, size.weight, QIcon::Disabled));
      };
      const std::vector<bool> sketch = mask("sketch");
      const std::vector<bool> spatial = mask("sketch-3d");
      CHECK(std::count(sketch.begin(), sketch.end(), true) > 0);
      CHECK(std::count(spatial.begin(), spatial.end(), true) > 0);
      struct Named {
        const char* name;
        const std::vector<bool>* drawing;
      };
      const Named sketches[] = {{"sketch", &sketch}, {"sketch-3d", &spatial}};
      for (const char* solid : {"extrude", "hole", "shell"}) {
        const std::vector<bool> other = mask(solid);
        for (const Named& own : sketches) {
          const double same = sameOutline(*own.drawing, other);
          if (same >= 0.5) {
            std::fprintf(stderr, "%s and %s at %d: %.2f of their outlines in common\n", own.name, solid, size.side,
                         same);
            CHECK(false);
          }
        }
      }
      // A 2D and a 3D sketch stay apart too.
      const double same = sameOutline(sketch, spatial);
      if (same >= 0.6) {
        std::fprintf(stderr, "sketch and sketch-3d at %d: %.2f of their outlines in common\n", size.side, same);
        CHECK(false);
      }
    }
  }
}

} // namespace

int sketchFeatureIconTests() {
  failures = 0;
  mappingTests();
  accentUseTests();
  accentColourTests();
  mutedOutlineTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchFeatureIconTests);
