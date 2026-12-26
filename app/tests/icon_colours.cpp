// SPDX-License-Identifier: MIT
// The icons' colour roles (mitcad#230): every colour of every icon has a
// role, the themed sources carry only the themes' colours on both themes,
// the warm colours stay with construction, status colours are readable on
// the dark theme, and disabled icons follow their own rule; Press Pull's
// arrow stays apart from Extrude's (mitcad#1660); the thin outline of the
// toolbar and the timeline halves only the outline's strokes (mitcad#2092);
// the action's mark is drawn in the action blue and no other warm colour is
// drawn outside construction and the warning (mitcad#5605); an add
// command's plus is the action's mark, never a status hue (mitcad#5576).
#include "UnitTests.hpp"
#include "framework/Icons.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <QColor>
#include <QDir>
#include <QFile>
#include <QIcon>
#include <QImage>
#include <QList>
#include <QPainter>
#include <QPixmap>
#include <QRect>
#include <QRegularExpression>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QSvgRenderer>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "icon_colours.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

constexpr IconRole kRoles[] = {
    IconRole::Outline,          IconRole::TopFace,         IconRole::SideFace,         IconRole::FarSide,
    IconRole::PaleSurface,      IconRole::Hollow,          IconRole::ConstructionNear, IconRole::ConstructionFar,
    IconRole::ConstructionLine, IconRole::Action,          IconRole::Sketch,           IconRole::Pencil,
    IconRole::Muted,            IconRole::SketchAccent,
};

QStringList iconNames() {
  QStringList names;
  for (const QString& file : QDir(QStringLiteral(":/icons")).entryList({QStringLiteral("*.svg")}, QDir::Files)) {
    names << file.chopped(4);
  }
  return names;
}

QByteArray iconSource(const QString& name) {
  QFile file(QStringLiteral(":/icons/%1.svg").arg(name));
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

QList<QColor> coloursOf(const QByteArray& svg) {
  static const QRegularExpression hex(QStringLiteral("#[0-9a-fA-F]{6}\\b"));
  QList<QColor> colours;
  QRegularExpressionMatchIterator matches = hex.globalMatch(QString::fromUtf8(svg));
  while (matches.hasNext()) {
    colours << QColor(matches.next().captured());
  }
  return colours;
}

int paintAttributes(const QByteArray& svg) {
  static const QRegularExpression attribute(QStringLiteral("\\b(fill|stroke|stop-color)=\"#[0-9a-fA-F]{6}\""));
  int count = 0;
  QRegularExpressionMatchIterator matches = attribute.globalMatch(QString::fromUtf8(svg));
  while (matches.hasNext()) {
    matches.next();
    ++count;
  }
  return count;
}

QRgb rgbOf(const QColor& colour) { return colour.rgb() & 0xffffff; }

double luminance(const QColor& color) {
  const auto channel = [](double v) { return v <= 0.04045 ? v / 12.92 : std::pow((v + 0.055) / 1.055, 2.4); };
  return 0.2126 * channel(color.redF()) + 0.7152 * channel(color.greenF()) + 0.0722 * channel(color.blueF());
}

double contrast(const QColor& a, const QColor& b) {
  const double la = luminance(a);
  const double lb = luminance(b);
  return (std::max(la, lb) + 0.05) / (std::min(la, lb) + 0.05);
}

bool closeOpacity(double a, double b) { return std::abs(a - b) < 0.01; }

// The highest alpha of an image.
int maxAlpha(const QImage& image) {
  int alpha = 0;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      alpha = std::max(alpha, image.pixelColor(x, y).alpha());
    }
  }
  return alpha;
}

// The specification's colours (the ticket's table).
void roleValueTests() {
  const auto is = [](const QColor& colour, QRgb rgb, double opacity) {
    return rgbOf(colour) == rgb && closeOpacity(colour.alphaF(), opacity);
  };
  CHECK(is(iconRoleColour(IconRole::Outline, true, true), 0xc9d8ee, 1.0));
  CHECK(is(iconRoleColour(IconRole::Outline, false, true), 0x34507a, 1.0));
  CHECK(is(iconRoleColour(IconRole::TopFace, true, false), 0xf0f6ff, 0.10)); // mitcad#5604
  CHECK(is(iconRoleColour(IconRole::TopFace, false, false), 0xffffff, 1.0));
  CHECK(is(iconRoleColour(IconRole::SideFace, true, false), 0xbcd0ee, 0.24));
  CHECK(is(iconRoleColour(IconRole::SideFace, false, false), 0x34507a, 0.16));
  CHECK(is(iconRoleColour(IconRole::FarSide, true, false), 0x6c8abc, 0.62));
  CHECK(is(iconRoleColour(IconRole::FarSide, false, false), 0x34507a, 0.38));
  CHECK(is(iconRoleColour(IconRole::PaleSurface, true, false), 0xbcd0ee, 0.14));
  CHECK(is(iconRoleColour(IconRole::PaleSurface, false, false), 0x34507a, 0.06));
  CHECK(is(iconRoleColour(IconRole::Hollow, true, false), 0xf0f6ff, 0.10));
  CHECK(is(iconRoleColour(IconRole::Hollow, false, false), 0xffffff, 1.0));
  CHECK(is(iconRoleColour(IconRole::ConstructionNear, true, true), 0xd6b46a, 1.0));
  CHECK(is(iconRoleColour(IconRole::ConstructionNear, true, false), 0xd6b46a, 0.20));
  CHECK(is(iconRoleColour(IconRole::ConstructionFar, true, false), 0xd6b46a, 0.10));
  CHECK(is(iconRoleColour(IconRole::ConstructionNear, false, true), 0xb07800, 1.0));
  CHECK(is(iconRoleColour(IconRole::ConstructionNear, false, false), 0xb07800, 0.22));
  CHECK(is(iconRoleColour(IconRole::ConstructionFar, false, false), 0xb07800, 0.12));
  CHECK(is(iconRoleColour(IconRole::Action, true, true), 0x5aa2ff, 1.0));
  CHECK(is(iconRoleColour(IconRole::Action, false, true), 0x1a6ee0, 1.0));
  CHECK(is(iconRoleColour(IconRole::Sketch, true, true), 0x5aa2ff, 1.0));
  CHECK(is(iconRoleColour(IconRole::Sketch, false, true), 0x1a6ee0, 1.0));
  CHECK(is(iconRoleColour(IconRole::Pencil, true, false), 0x5aa2ff, 0.35));
  CHECK(is(iconRoleColour(IconRole::Pencil, true, true), 0x5aa2ff, 1.0));
  CHECK(is(iconRoleColour(IconRole::Pencil, false, false), 0x1a6ee0, 0.25));
  CHECK(is(iconRoleColour(IconRole::Pencil, false, true), 0x1a6ee0, 1.0));
  // The sketches' violet (mitcad#2785): the sketch pencil's, its fill at
  // the pencil's faint opacity (mitcad#2869).
  CHECK(is(iconRoleColour(IconRole::SketchAccent, true, true), 0xdc80ff, 1.0));
  CHECK(is(iconRoleColour(IconRole::SketchAccent, true, false), 0xdc80ff, 0.35));
  CHECK(is(iconRoleColour(IconRole::SketchAccent, false, true), 0x922fc0, 1.0));
  CHECK(is(iconRoleColour(IconRole::SketchAccent, false, false), 0x922fc0, 0.25));
  // The source colours of the table.
  CHECK(iconRole(QColor(0x2b, 0x3a, 0x4a)) == IconRole::Outline);
  CHECK(iconRole(QColor(0x3f, 0x4d, 0x66)) == IconRole::Outline);
  CHECK(iconRole(QColor(0xc9, 0xdd, 0xf6)) == IconRole::TopFace);
  CHECK(iconRole(QColor(0x9c, 0xc0, 0xec)) == IconRole::SideFace);
  CHECK(iconRole(QColor(0x7a, 0xa6, 0xdc)) == IconRole::FarSide);
  CHECK(iconRole(QColor(0xdb, 0xe7, 0xf7)) == IconRole::PaleSurface);
  CHECK(iconRole(QColor(0xff, 0xff, 0xff)) == IconRole::Hollow);
  CHECK(iconRole(QColor(0xf3, 0xc4, 0x8a)) == IconRole::ConstructionNear);
  CHECK(iconRole(QColor(0xf6, 0xdc, 0xb6)) == IconRole::ConstructionFar);
  CHECK(iconRole(QColor(0xe0, 0x7b, 0x1a)) == IconRole::Action);
  CHECK(iconRole(QColor(0x1f, 0x5f, 0xc0)) == IconRole::Sketch);
  CHECK(iconRole(QColor(0xf2, 0xc1, 0x4e)) == IconRole::Pencil);
  CHECK(iconRole(QColor(0xa0, 0x40, 0xd0)) == IconRole::SketchAccent);
  CHECK(!iconRole(QColor(0x12, 0x34, 0x56)).has_value());
  // Opacities as attributes, not rgba().
  const QByteArray svg = "<svg stroke=\"#2b3a4a\"><path fill=\"#c9ddf6\"/><stop stop-color=\"#7aa6dc\"/>"
                         "<path fill=\"#f3c48a\" stroke=\"#d9801a\"/></svg>";
  const QByteArray dark = themedIconSvg(svg, true);
  CHECK(dark.contains("stroke=\"#c9d8ee\">"));
  CHECK(dark.contains("fill=\"#f0f6ff\" fill-opacity=\"0.1\""));
  CHECK(dark.contains("stop-color=\"#6c8abc\" stop-opacity=\"0.62\""));
  CHECK(dark.contains("fill=\"#d6b46a\" fill-opacity=\"0.2\" stroke=\"#d6b46a\"/>"));
  const QByteArray light = themedIconSvg(svg, false);
  CHECK(light.contains("stroke=\"#34507a\">"));
  CHECK(light.contains("fill=\"#ffffff\"/>"));
  CHECK(light.contains("fill=\"#b07800\" fill-opacity=\"0.22\" stroke=\"#b07800\"/>"));
  // An unknown colour is left as drawn.
  CHECK(themedIconSvg("<path fill=\"#123456\"/>", true) == "<path fill=\"#123456\"/>");
}

// Every colour of every icon is a role's, on both themes, and the themed
// icons carry only the themes' colours.
void iconSourceTests() {
  const QStringList names = iconNames();
  CHECK(names.size() > 150);
  QSet<QRgb> statusSources;
  for (const QString& name : names) {
    const QByteArray svg = iconSource(name);
    CHECK(!svg.isEmpty());
    // Every colour is in a fill, stroke or gradient stop, and the roles own
    // the opacities.
    const QList<QColor> colours = coloursOf(svg);
    if (colours.size() != paintAttributes(svg)) {
      std::fprintf(stderr, "%s: a colour outside fill, stroke and stop-color\n", qPrintable(name));
      CHECK(colours.size() == paintAttributes(svg));
    }
    CHECK(!svg.contains("opacity") && !svg.contains("rgb("));
    for (const QColor& colour : colours) {
      const std::optional<IconRole> role = iconRole(colour);
      if (!role) {
        std::fprintf(stderr, "%s: %s has no role\n", qPrintable(name), qPrintable(colour.name()));
        CHECK(role.has_value());
      } else if (*role == IconRole::Status) {
        statusSources.insert(rgbOf(colour));
      }
    }
  }
  CHECK(!statusSources.isEmpty());
  for (const bool dark : {false, true}) {
    QSet<QRgb> allowed;
    for (const IconRole role : kRoles) {
      allowed.insert(rgbOf(iconRoleColour(role, dark, false)));
      allowed.insert(rgbOf(iconRoleColour(role, dark, true)));
    }
    for (const QRgb status : statusSources) {
      allowed.insert(rgbOf(iconRoleColour(IconRole::Status, dark, false, QColor::fromRgb(status))));
    }
    const QSet<QRgb> disabledAllowed{rgbOf(iconRoleColour(IconRole::Outline, dark, true)), QRgb(0xffffff)};
    for (const QString& name : names) {
      const QByteArray source = iconSource(name);
      const QByteArray themed = themedIconSvg(source, dark);
      CHECK(QSvgRenderer(themed).isValid());
      CHECK(!themed.contains("rgba("));
      for (const QColor& colour : coloursOf(themed)) {
        if (!allowed.contains(rgbOf(colour))) {
          std::fprintf(stderr, "%s (%s): %s is not a theme colour\n", qPrintable(name), dark ? "dark" : "light",
                       qPrintable(colour.name()));
          CHECK(allowed.contains(rgbOf(colour)));
        }
      }
      // Disabled: the outline colour only (and the light theme's white).
      const QByteArray disabled = themedIconSvg(source, dark, true);
      CHECK(QSvgRenderer(disabled).isValid());
      for (const QColor& colour : coloursOf(disabled)) {
        const bool fine = disabledAllowed.contains(rgbOf(colour)) && !(dark && rgbOf(colour) == 0xffffff);
        if (!fine) {
          std::fprintf(stderr, "%s (%s, disabled): %s\n", qPrintable(name), dark ? "dark" : "light",
                       qPrintable(colour.name()));
          CHECK(fine);
        }
      }
    }
  }
  // Warm colours are for construction and inspection: these icons draw
  // bodies and faces and keep none of them.
  for (const char* name : {"press-pull", "face-edit", "replace-face", "rib", "web", "environment", "isolate"}) {
    const QList<QColor> colours = coloursOf(iconSource(QString::fromLatin1(name)));
    CHECK(!colours.isEmpty());
    for (const QColor& colour : colours) {
      const std::optional<IconRole> role = iconRole(colour);
      const bool warm = role == IconRole::ConstructionNear || role == IconRole::ConstructionFar ||
                        role == IconRole::ConstructionLine || role == IconRole::Status;
      if (warm) {
        std::fprintf(stderr, "%s: warm %s\n", name, qPrintable(colour.name()));
      }
      CHECK(!warm);
    }
  }
  // Status colours keep their meaning: as drawn on the light theme, on the
  // dark theme at least 3:1 against its surface, and unchanged where they
  // already are.
  const QColor surface(0x2a, 0x2b, 0x2f);
  // An error's, a success's and a warning's are the role table's
  // (mitcad#1041): the error's red, the success's green, the warning's
  // yellow.
  CHECK(iconStatusRole(QColor(0xe0, 0x30, 0x20)) == mitcad::ColorRole::ErrorBorder);
  CHECK(iconStatusRole(QColor(0x3a, 0xa3, 0x5b)) == mitcad::ColorRole::DropAllowed);
  CHECK(iconStatusRole(QColor(0xf0, 0xb4, 0x29)) == mitcad::ColorRole::WarningBadge);
  CHECK(!iconStatusRole(QColor(0x8a, 0x3c, 0xc8)).has_value());
  for (const QRgb status : statusSources) {
    const QColor source = QColor::fromRgb(status);
    const QColor dark = iconRoleColour(IconRole::Status, true, false, source);
    CHECK(contrast(dark, surface) >= 3.0);
    if (const auto role = iconStatusRole(source)) {
      CHECK(rgbOf(iconRoleColour(IconRole::Status, false, false, source)) ==
            rgbOf(mitcad::themeColor(*role, false)));
      CHECK(rgbOf(dark) == rgbOf(mitcad::themeColor(*role, true)));
      continue;
    }
    CHECK(rgbOf(iconRoleColour(IconRole::Status, false, false, source)) == status);
    if (contrast(source, surface) >= 3.0) {
      CHECK(rgbOf(dark) == status);
    } else {
      CHECK(std::abs(dark.hslHueF() - source.hslHueF()) < 0.02);
    }
  }
}

// The action's mark (a plus, an arrow, a turning arrow) is drawn in the
// theme's action blue, not in its source's orange (mitcad#230, mitcad#5605:
// ui-conventions.md §11). No icon draws an orange or amber outside the
// construction roles and the warning's yellow, and the status colours that
// keep their own colour are the listed ones, none of them warm.
void actionMarkTests() {
  for (const bool dark : {false, true}) {
    const QRgb blue = rgbOf(mitcad::themeColor(mitcad::ColorRole::Action, dark));
    CHECK(rgbOf(iconRoleColour(IconRole::Action, dark, true)) == blue);
    CHECK(rgbOf(iconRoleColour(IconRole::Action, dark, false)) == blue);
    CHECK(closeOpacity(iconRoleColour(IconRole::Action, dark, true).alphaF(), 1.0));
  }
  CHECK(iconRole(QColor(0xe0, 0x7b, 0x1a)) == IconRole::Action);
  // A warm colour: an orange to an amber or a yellow, saturated and bright
  // enough to read as one.
  const auto warm = [](const QColor& colour) {
    const int hue = colour.hsvHue();
    return hue >= 15 && hue <= 60 && colour.hsvSaturationF() >= 0.4f && colour.valueF() >= 0.4f;
  };
  CHECK(warm(QColor(0xe0, 0x7b, 0x1a)));
  // The status colours drawn as they are: a projection's blue and a purple.
  const QSet<QRgb> kept{0x2a5cc0, 0x8a3cc8};
  QSet<QRgb> sources;
  for (const QString& name : iconNames()) {
    for (const QColor& colour : coloursOf(iconSource(name))) {
      sources.insert(rgbOf(colour));
    }
  }
  CHECK(!sources.isEmpty());
  for (const QRgb rgb : sources) {
    const QColor source = QColor::fromRgb(rgb);
    const std::optional<IconRole> role = iconRole(source);
    if (!role) {
      continue; // iconSourceTests reports a colour without a role
    }
    if (*role == IconRole::Status && !iconStatusRole(source)) {
      if (!kept.contains(rgb)) {
        std::fprintf(stderr, "%s keeps its own colour and is not listed as kept\n", qPrintable(source.name()));
      }
      CHECK(kept.contains(rgb));
    }
    const bool construction = *role == IconRole::ConstructionNear || *role == IconRole::ConstructionFar ||
                              *role == IconRole::ConstructionLine;
    const bool warning = iconStatusRole(source) == mitcad::ColorRole::WarningBadge;
    if (construction || warning) {
      continue;
    }
    for (const bool dark : {false, true}) {
      for (const bool stroke : {false, true}) {
        const QColor shown = iconRoleColour(*role, dark, stroke, source);
        if (warm(shown)) {
          std::fprintf(stderr, "%s is drawn warm (%s) on the %s theme\n", qPrintable(source.name()),
                       qPrintable(shown.name()), dark ? "dark" : "light");
        }
        CHECK(!warm(shown));
      }
    }
  }
}

// Disabled icons are painted at 34 %, on both themes; the normal ones are
// opaque where they are drawn.
void disabledTests() {
  const int most = qRound(kDisabledIconOpacity * 255) + 1;
  for (const IconBackdrop backdrop : {IconBackdrop::Light, IconBackdrop::Dark}) {
    for (const QString& name : iconNames()) {
      const QIcon icon = themeIcon(name, backdrop);
      const QImage disabled =
          icon.pixmap(QSize(24, 24), 1.0, QIcon::Disabled).toImage().convertToFormat(QImage::Format_ARGB32);
      const int alpha = maxAlpha(disabled);
      if (alpha == 0 || alpha > most) {
        std::fprintf(stderr, "%s: disabled alpha %d\n", qPrintable(name), alpha);
        CHECK(alpha > 0 && alpha <= most);
      }
    }
    const QImage normal = themeIcon(QStringLiteral("extrude"), backdrop)
                              .pixmap(QSize(24, 24), 1.0)
                              .toImage()
                              .convertToFormat(QImage::Format_ARGB32);
    CHECK(maxAlpha(normal) == 255);
  }
}

// The bounds of an icon's action (orange) pixels, drawn from its source at
// 48 px: anti-aliased edges blended with other colours are left out.
QRect actionBounds(const QString& name) {
  QImage image(48, 48, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  QSvgRenderer(iconSource(name)).render(&painter);
  painter.end();
  image = image.convertToFormat(QImage::Format_ARGB32);
  const QColor action(0xe0, 0x7b, 0x1a);
  QRect bounds;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      const QColor pixel = image.pixelColor(x, y);
      const bool orange = pixel.alpha() == 255 && std::abs(pixel.red() - action.red()) < 24 &&
                          std::abs(pixel.green() - action.green()) < 24 &&
                          std::abs(pixel.blue() - action.blue()) < 24;
      if (orange) {
        bounds |= QRect(x, y, 1, 1);
      }
    }
  }
  return bounds;
}

// Press Pull and Extrude stay apart at ribbon size (mitcad#1660, GitHub
// mitcad/Mitcad#252): Extrude's arrow points up, Press Pull's two-way arrow
// runs sideways across the box's side face.
void pressPullTests() {
  const QRect extrude = actionBounds(QStringLiteral("extrude"));
  const QRect pressPull = actionBounds(QStringLiteral("press-pull"));
  CHECK(!extrude.isEmpty() && !pressPull.isEmpty());
  CHECK(extrude.height() > extrude.width());
  CHECK(pressPull.width() > pressPull.height());
  // The arrow crosses the box, not above it: its middle is in the icon's
  // lower half.
  CHECK(pressPull.center().y() > 24);
}

// The first element of `svg` that matches `pattern` (a regular expression
// for its start tag), empty when there is none.
QString element(const QByteArray& svg, const QString& pattern) {
  const QRegularExpressionMatch match = QRegularExpression(pattern).match(QString::fromUtf8(svg));
  return match.hasMatch() ? match.captured() : QString();
}

// The thin outline (mitcad#2092): the Outline role's strokes, the root's and
// an inherited or own one, at half their width; an action stroke that took
// the root's 1.3 keeps 1.3, one with its own width keeps it, and so do the
// sketch's strokes. Every icon stays a valid drawing with the same colours.
void outlineWeightTests() {
  // Dimension: an action rectangle with no width of its own, a sketch line
  // with its own 1.6, outline lines that take the root's.
  const QByteArray dimension = iconSource(QStringLiteral("dimension"));
  CHECK(!dimension.isEmpty());
  CHECK(themedIconSvg(dimension, false, false, 1.0) == themedIconSvg(dimension, false));
  for (const bool dark : {false, true}) {
    const QByteArray thin = themedIconSvg(dimension, dark, false, kThinOutlineWeight);
    const QString root = element(thin, QStringLiteral("<svg [^>]*>"));
    CHECK(root.contains(QStringLiteral("stroke-width=\"0.65\"")));
    const QString action = element(thin, QStringLiteral("<rect [^>]*>"));
    CHECK(action.contains(QStringLiteral("stroke-width=\"1.3\"")));
    CHECK(action.contains(QStringLiteral("stroke=\"%1\"")
                              .arg(iconRoleColour(IconRole::Action, dark, true).name(QColor::HexRgb))));
    const QString sketch = element(thin, QStringLiteral("<path d=\"M3 20 H21\"[^>]*>"));
    CHECK(sketch.contains(QStringLiteral("stroke-width=\"1.6\"")));
    // The outline's own lines inherit the root's 0.65.
    CHECK(!element(thin, QStringLiteral("<path d=\"M3 10 H21\"[^>]*>")).contains(QStringLiteral("stroke-width")));
  }
  // Extrude: the action arrows' own 1.8 stays.
  const QByteArray extrude = themedIconSvg(iconSource(QStringLiteral("extrude")), false, false, kThinOutlineWeight);
  CHECK(element(extrude, QStringLiteral("<path d=\"M12 13 V3\"[^>]*>")).contains(QStringLiteral("stroke-width=\"1.8\"")));
  // Bearing: a group's own outline width of 1 halved.
  const QByteArray bearing = themedIconSvg(iconSource(QStringLiteral("bearing")), false, false, kThinOutlineWeight);
  CHECK(element(bearing, QStringLiteral("<g [^>]*>")).contains(QStringLiteral("stroke-width=\"0.5\"")));
  for (const QString& name : iconNames()) {
    const QByteArray source = iconSource(name);
    const QByteArray thin = themedIconSvg(source, false, false, kThinOutlineWeight);
    if (!QSvgRenderer(thin).isValid() || paintAttributes(thin) != paintAttributes(themedIconSvg(source, false))) {
      std::fprintf(stderr, "%s: the thin outline's drawing differs\n", qPrintable(name));
      CHECK(false);
    }
  }
  // An action's icon (a copy of themeIcon's) made thin again by its name;
  // another icon stays as it is.
  const QIcon icon = themeIcon(QStringLiteral("dimension"));
  const QIcon thinIcon = withOutlineWeight(icon, kThinOutlineWeight);
  CHECK(thinIcon.cacheKey() == themeIcon(QStringLiteral("dimension"), IconBackdrop::Palette, kThinOutlineWeight).cacheKey());
  CHECK(thinIcon.cacheKey() != icon.cacheKey());
  const QIcon swatch = swatchIcon(Qt::red);
  CHECK(withOutlineWeight(swatch, kThinOutlineWeight).cacheKey() == swatch.cacheKey());
}

// A straight stroke of a path: from (x1, y1) to (x2, y2).
struct Segment {
  double x1 = 0;
  double y1 = 0;
  double x2 = 0;
  double y2 = 0;
};

// The straight strokes of a path's `d` when it is only moves each followed
// by one line (M x y then V, H or L); empty for anything else (curves, arcs,
// a polyline, relative commands).
QList<Segment> straightStrokes(const QString& d) {
  static const QRegularExpression token(QStringLiteral("([MLVH])|(-?[0-9]*\\.?[0-9]+)"));
  QList<QString> tokens;
  QRegularExpressionMatchIterator matches = token.globalMatch(d);
  int covered = 0;
  while (matches.hasNext()) {
    const QRegularExpressionMatch match = matches.next();
    tokens << match.captured();
    covered += int(match.capturedLength());
  }
  // Nothing but the tokens, spaces and commas.
  QString rest = d;
  rest.remove(QRegularExpression(QStringLiteral("[\\s,]")));
  if (rest.size() != covered) {
    return {};
  }
  QList<Segment> segments;
  int i = 0;
  const auto number = [&tokens](int at, double& value) {
    bool ok = false;
    value = at < tokens.size() ? tokens.at(at).toDouble(&ok) : 0.0;
    return ok;
  };
  while (i < tokens.size()) {
    Segment segment;
    if (tokens.at(i) != QLatin1String("M") || !number(i + 1, segment.x1) || !number(i + 2, segment.y1) ||
        i + 3 >= tokens.size()) {
      return {};
    }
    const QString command = tokens.at(i + 3);
    segment.x2 = segment.x1;
    segment.y2 = segment.y1;
    if (command == QLatin1String("V") && number(i + 4, segment.y2)) {
      i += 5;
    } else if (command == QLatin1String("H") && number(i + 4, segment.x2)) {
      i += 5;
    } else if (command == QLatin1String("L") && number(i + 4, segment.x2) && number(i + 5, segment.y2)) {
      i += 6;
    } else {
      return {};
    }
    segments << segment;
  }
  return segments;
}

// Whether a path's `d` draws a plus: two straight strokes, one upright and
// one level, each crossing the other inside its length.
bool drawsPlus(const QString& d) {
  const QList<Segment> segments = straightStrokes(d);
  if (segments.size() != 2) {
    return false;
  }
  const auto upright = [](const Segment& s) { return s.x1 == s.x2 && s.y1 != s.y2; };
  const auto level = [](const Segment& s) { return s.y1 == s.y2 && s.x1 != s.x2; };
  const Segment* up = upright(segments.at(0)) ? &segments.at(0) : upright(segments.at(1)) ? &segments.at(1) : nullptr;
  const Segment* across = level(segments.at(0)) ? &segments.at(0) : level(segments.at(1)) ? &segments.at(1) : nullptr;
  if (up == nullptr || across == nullptr || up == across) {
    return false;
  }
  const auto inside = [](double value, double a, double b) { return value > std::min(a, b) && value < std::max(a, b); };
  return inside(up->x1, across->x1, across->x2) && inside(across->y1, up->y1, up->y2);
}

// The colour of each plus an icon draws in its own stroke colour (a plus
// that takes the root's stroke is the outline's).
QList<QColor> plusColours(const QByteArray& svg) {
  static const QRegularExpression path(QStringLiteral("<path\\b[^>]*>"));
  static const QRegularExpression d(QStringLiteral("\\bd=\"([^\"]*)\""));
  static const QRegularExpression stroke(QStringLiteral("\\bstroke=\"(#[0-9a-fA-F]{6})\""));
  QList<QColor> colours;
  QRegularExpressionMatchIterator paths = path.globalMatch(QString::fromUtf8(svg));
  while (paths.hasNext()) {
    const QString element = paths.next().captured();
    const QRegularExpressionMatch shape = d.match(element);
    const QRegularExpressionMatch colour = stroke.match(element);
    if (shape.hasMatch() && colour.hasMatch() && drawsPlus(shape.captured(1))) {
      colours << QColor(colour.captured(1));
    }
  }
  return colours;
}

// The plus of an add command is the action's mark (mitcad#5576, "11.
// Icons": its source's #e07b1a, the Action role, drawn in the action blue):
// never a status hue (the success's green and the other status
// colours are reserved, "4. Colors" rule 1). The top bar's +, New Design…,
// the Property Sets window's Add… and the Start page's add rows show it.
void actionPlusTests() {
  // The plus is found where it is drawn, and only a plus.
  CHECK(drawsPlus(QStringLiteral("M12 4 V20 M4 12 H20")));
  CHECK(drawsPlus(QStringLiteral("M8 14 H16 M12 10 V18")));
  CHECK(drawsPlus(QStringLiteral("M12,4 L12,20 M4,12 L20,12")));
  CHECK(!drawsPlus(QStringLiteral("M4 21 V12 M12 4 H21")));   // an L, not crossing
  CHECK(!drawsPlus(QStringLiteral("M10.5 10 V18 M13.5 10 V18"))); // two upright strokes
  CHECK(!drawsPlus(QStringLiteral("M12 4 V20")));
  CHECK(!drawsPlus(QStringLiteral("M5 5 L19 19 M19 5 L5 19"))); // a cross mark, not a plus
  CHECK(!drawsPlus(QStringLiteral("M12 4 V20 M4 12 H20 M3 3 H5")));
  CHECK(!drawsPlus(QStringLiteral("M12 4 C12 8 12 16 12 20 M4 12 H20")));
  const QByteArray green = "<svg stroke=\"#2b3a4a\"><path d=\"M12 4 V20 M4 12 H20\" stroke=\"#3aa35b\"/></svg>";
  CHECK(plusColours(green) == QList<QColor>{QColor(0x3a, 0xa3, 0x5b)});
  CHECK(plusColours("<svg stroke=\"#2b3a4a\"><path d=\"M12 4 V20 M4 12 H20\"/></svg>").isEmpty());

  // The add icons draw their plus in the action's colour.
  for (const char* name : {"add", "new-design"}) {
    const QList<QColor> pluses = plusColours(iconSource(QString::fromLatin1(name)));
    if (pluses.size() != 1 || iconRole(pluses.constFirst()) != IconRole::Action) {
      std::fprintf(stderr, "%s: its plus is not the action's colour\n", name);
      CHECK(false);
    }
  }
  // No icon draws a plus in a status hue.
  for (const QString& name : iconNames()) {
    for (const QColor& colour : plusColours(iconSource(name))) {
      if (iconRole(colour) == IconRole::Status) {
        std::fprintf(stderr, "%s: a plus in the status colour %s\n", qPrintable(name), qPrintable(colour.name()));
        CHECK(false);
      }
    }
  }
}

// With MITCAD_ICON_PREVIEW set to a folder: every icon on the dark and the
// light theme's surface, normal over disabled, for a look at the colours.
void writePreviews() {
  const QString folder = qEnvironmentVariable("MITCAD_ICON_PREVIEW");
  if (folder.isEmpty()) {
    return;
  }
  QDir().mkpath(folder);
  const QStringList names = iconNames();
  const int columns = 12;
  const int cellWidth = 96;
  const int cellHeight = 112;
  const int rows = (int(names.size()) + columns - 1) / columns;
  for (const bool dark : {true, false}) {
    QImage sheet(columns * cellWidth, rows * cellHeight, QImage::Format_ARGB32);
    sheet.fill(dark ? QColor(0x2a, 0x2b, 0x2f) : QColor(0xf3, 0xf3, 0xf5));
    QPainter painter(&sheet);
    for (int i = 0; i < names.size(); ++i) {
      const QIcon icon = themeIcon(names.at(i), dark ? IconBackdrop::Dark : IconBackdrop::Light);
      const QPoint cell((i % columns) * cellWidth, (i / columns) * cellHeight);
      painter.drawPixmap(cell + QPoint(24, 6), icon.pixmap(QSize(48, 48), 1.0));
      painter.drawPixmap(cell + QPoint(24, 58), icon.pixmap(QSize(48, 48), 1.0, QIcon::Disabled));
    }
    painter.end();
    const QString file = folder + (dark ? QStringLiteral("/icons-dark.png") : QStringLiteral("/icons-light.png"));
    CHECK(sheet.save(file));
  }
  // The names in the sheets' order, row by row (the offscreen platform has
  // no fonts to write them with).
  QFile index(folder + QStringLiteral("/icons.txt"));
  CHECK(index.open(QIODevice::WriteOnly | QIODevice::Text));
  for (int row = 0; row < rows; ++row) {
    index.write(names.mid(row * columns, columns).join(QStringLiteral(", ")).toUtf8() + "\n");
  }
}

} // namespace

int iconColourTests() {
  failures = 0;
  roleValueTests();
  iconSourceTests();
  actionMarkTests();
  disabledTests();
  pressPullTests();
  outlineWeightTests();
  actionPlusTests();
  writePreviews();
  return failures;
}
MITCAD_UNIT_TEST(iconColourTests);
