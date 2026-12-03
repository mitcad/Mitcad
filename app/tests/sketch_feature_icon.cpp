// SPDX-License-Identifier: MIT
// The sketch features' icons stand apart in the timeline and the History
// list (mitcad#2785, GitHub mitcad/Mitcad#715) by the sketches' own violet:
// the sketch pencil is drawn in it, on the commands and the features alike
// (mitcad#2869). A 2D sketch feature is Create Sketch's drawing, the violet
// pencil over a pale plane; a 3D sketch a route out of the plane drawn by
// the same pencil. The violet is apart from the solids' and the action's
// blue, the construction amber, the status hues and the search's teal and
// reads on both themes; the solid features keep none of it; and with the
// colours muted (the disabled drawing, one colour) the sketches' outlines
// still differ from Extrude's, Hole's and Shell's at the timeline's size with
// its thin outline and at the History list's. The pencil keeps the blue
// pencil's faint fill and the common line weight, so that the Sketch button
// sits calmly beside its neighbours.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "framework/Icons.hpp"
#include "framework/Theme.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <iterator>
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
const char* const kSketchIcons[] = {"sketch-feature", "sketch-feature-locked", "sketch-3d-feature",
                                    "sketch-3d-feature-locked"};

// The commands' icons with a pencil, drawn in the sketches' violet
// (mitcad#2869): Create Sketch and its locked and 3D forms.
const char* const kPencilCommandIcons[] = {"sketch", "sketch-locked", "sketch-3d"};

// The sketch commands' icons without a pencil, which have nothing to draw
// in the violet: Finish Sketch's check and the locked 3D sketch's route.
const char* const kOtherCommandIcons[] = {"finish-sketch", "sketch-3d-locked"};

// Each feature icon and the command icon it repeats: a 2D sketch feature is
// Create Sketch's drawing (mitcad#2869).
struct SameDrawing {
  const char* feature;
  const char* command;
};
const SameDrawing kSameDrawings[] = {{"sketch-feature", "sketch"}, {"sketch-feature-locked", "sketch-locked"}};

// Solid features of a long timeline, which keep the blue family.
const char* const kSolidIcons[] = {"extrude", "hole",  "shell",  "revolve", "fillet",
                                   "chamfer", "draft", "thread", "mirror",  "press-pull"};

QByteArray iconSource(const QString& name) {
  QFile file(QStringLiteral(":/icons/%1.svg").arg(name));
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

// True when the source draws anything in a role.
bool hasRole(const QString& name, IconRole role) {
  static const QRegularExpression hex(QStringLiteral("#[0-9a-fA-F]{6}\\b"));
  QRegularExpressionMatchIterator matches = hex.globalMatch(QString::fromUtf8(iconSource(name)));
  while (matches.hasNext()) {
    if (iconRole(QColor(matches.next().captured())) == role) {
      return true;
    }
  }
  return false;
}

// True when the source draws anything in the sketches' accent.
bool hasSketchAccent(const QString& name) { return hasRole(name, IconRole::SketchAccent); }

// The drawing of a source without its comments.
QString drawingOf(const QString& name) {
  static const QRegularExpression comment(QStringLiteral("<!--[\\s\\S]*?-->"));
  return QString::fromUtf8(iconSource(name)).remove(comment).trimmed();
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
  CHECK(featureIcon(QStringLiteral("sketch")) == QStringLiteral("sketch-feature"));
  CHECK(featureIcon(QStringLiteral("spatial_sketch")) == QStringLiteral("sketch-3d-feature"));
  CHECK(featureIcon(QStringLiteral("extrude")) == QStringLiteral("extrude"));
  CHECK(featureIcon(QStringLiteral("hole")) == QStringLiteral("hole"));
  CHECK(featureIcon(QStringLiteral("shell")) == QStringLiteral("shell"));
}

// The sketch features and the sketch commands' pencils carry the accent, no
// sketch icon the blue pencil, the solid features none of it.
void accentUseTests() {
  std::vector<const char*> pencils(std::begin(kSketchIcons), std::end(kSketchIcons));
  pencils.insert(pencils.end(), std::begin(kPencilCommandIcons), std::end(kPencilCommandIcons));
  for (const char* name : pencils) {
    CHECK(!iconSource(QString::fromLatin1(name)).isEmpty());
    if (!hasSketchAccent(QString::fromLatin1(name))) {
      std::fprintf(stderr, "%s: no sketch accent\n", name);
      CHECK(false);
    }
  }
  std::vector<const char*> sketches = pencils;
  sketches.insert(sketches.end(), std::begin(kOtherCommandIcons), std::end(kOtherCommandIcons));
  for (const char* name : sketches) {
    CHECK(!iconSource(QString::fromLatin1(name)).isEmpty());
    if (hasRole(QString::fromLatin1(name), IconRole::Pencil)) {
      std::fprintf(stderr, "%s: a sketch icon with the blue pencil\n", name);
      CHECK(false);
    }
  }
  // A 2D sketch feature is Create Sketch's drawing.
  for (const SameDrawing& same : kSameDrawings) {
    const QString feature = drawingOf(QString::fromLatin1(same.feature));
    CHECK(!feature.isEmpty());
    if (feature != drawingOf(QString::fromLatin1(same.command))) {
      std::fprintf(stderr, "%s: not the drawing of %s\n", same.feature, same.command);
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
    // The pencil's fill is the accent at the blue pencil's faint opacity
    // (mitcad#2869), so that its outline carries the hue.
    const QColor fill = iconRoleColour(IconRole::SketchAccent, dark, false);
    CHECK((fill.rgb() & 0xffffff) == (accent.rgb() & 0xffffff));
    CHECK(std::abs(fill.alphaF() - iconRoleColour(IconRole::Pencil, dark, false).alphaF()) < 0.01f);
    CHECK(fill.alphaF() < 0.5f);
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
    // Drawn in the timeline and on the toolbar's thin outline: the sketches'
    // pencil shows the accent, the solid features do not.
    const IconBackdrop backdrop = dark ? IconBackdrop::Dark : IconBackdrop::Light;
    for (const char* name : {"sketch-feature", "sketch-3d-feature", "sketch"}) {
      CHECK(pixelsNear(render(QString::fromLatin1(name), backdrop, 24, kThinOutlineWeight, QIcon::Normal), accent) >=
            4);
    }
    for (const char* name : {"extrude", "hole", "shell"}) {
      CHECK(pixelsNear(render(QString::fromLatin1(name), backdrop, 24, kThinOutlineWeight, QIcon::Normal), accent) ==
            0);
    }
  }
}

// The accent is one hue on both themes: the dark theme's violet is the light
// theme's made lighter, not a greyer or bluer one (mitcad#2869).
void accentHueTests() {
  const QColor light = iconRoleColour(IconRole::SketchAccent, false, true);
  const QColor dark = iconRoleColour(IconRole::SketchAccent, true, true);
  if (hueDistance(light, dark) > 10.0) {
    std::fprintf(stderr, "the sketch accent's hues differ by %.1f degrees\n", hueDistance(light, dark));
    CHECK(false);
  }
  // A clear violet on the dark theme: fully saturated, and lighter than the
  // light theme's.
  CHECK(dark.hslSaturationF() > 0.95f);
  CHECK(dark.lightnessF() > light.lightnessF());
}

// The sketches' pencil is the blue pencil's drawing in the violet
// (mitcad#2869): one filled pencil and its ferrule line, no stroke wider than
// the common 1.3, over a pale plane (the pale surface's role, no violet
// sheet), and no drawn contour or end points of the earlier sketch feature
// icons.
void pencilTests() {
  static const QRegularExpression element(QStringLiteral("<(path|circle|rect|ellipse)\\b[^>]*>"));
  static const QRegularExpression width(QStringLiteral("\\bstroke-width=\"([^\"]*)\""));
  const QString accent = QStringLiteral("\"#a040d0\"");
  const QString pale = QStringLiteral("fill=\"#dbe7f7\"");
  std::vector<const char*> pencils(std::begin(kSketchIcons), std::end(kSketchIcons));
  pencils.push_back("sketch");
  pencils.push_back("sketch-locked");
  for (const char* name : pencils) {
    const QString source = QString::fromUtf8(iconSource(QString::fromLatin1(name)));
    CHECK(!source.isEmpty());
    int bodies = 0;
    int lines = 0;
    int planes = 0;
    QRegularExpressionMatchIterator elements = element.globalMatch(source);
    while (elements.hasNext()) {
      const QRegularExpressionMatch match = elements.next();
      const QString text = match.captured();
      const bool filled = text.contains(QStringLiteral("fill=") + accent);
      const bool stroked = text.contains(QStringLiteral("stroke=") + accent);
      if (filled && stroked && match.captured(1) == QLatin1String("path")) {
        ++bodies;
      } else if (stroked && !filled) {
        ++lines;
      } else if (filled) {
        std::fprintf(stderr, "%s: a violet fill that is not the pencil\n", name);
        CHECK(false);
      }
      if (stroked) {
        const QRegularExpressionMatch own = width.match(text);
        if (own.hasMatch() && own.captured(1).toDouble() > 1.3) {
          std::fprintf(stderr, "%s: a pencil stroke of width %s\n", name, qPrintable(own.captured(1)));
          CHECK(false);
        }
      }
      planes += text.contains(pale) ? 1 : 0;
    }
    if (bodies != 1 || lines != 1 || planes != 1) {
      std::fprintf(stderr, "%s: %d pencils, %d ferrule lines, %d pale planes\n", name, bodies, lines, planes);
      CHECK(false);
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
      const std::vector<bool> sketch = mask("sketch-feature");
      const std::vector<bool> spatial = mask("sketch-3d-feature");
      CHECK(std::count(sketch.begin(), sketch.end(), true) > 0);
      CHECK(std::count(spatial.begin(), spatial.end(), true) > 0);
      struct Named {
        const char* name;
        const std::vector<bool>* drawing;
      };
      const Named sketches[] = {{"sketch-feature", &sketch}, {"sketch-3d-feature", &spatial}};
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
  accentHueTests();
  pencilTests();
  mutedOutlineTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchFeatureIconTests);
