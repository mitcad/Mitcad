// SPDX-License-Identifier: MIT
// The user coordinate system in the drafting views (mitcad#4902): the UCS
// read from the model's `drafting_view` answer and kept with the tiles, a
// point of the space in its coordinates (the readout), where the UCS icon
// goes (at the origin when it fits, else in the lower left corner, none
// when off) and the icon painted. Plain Qt on the offscreen platform.
#include "UnitTests.hpp"
#include "drawings/DraftingTiles.hpp"

#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QPainter>
#include <QTransform>

#include <cmath>
#include <cstdio>
#include <optional>

namespace {

using mitcad::drawings::DraftingTiles;
using mitcad::drawings::DraftingUcs;
using mitcad::drawings::DraftingUcsIcon;
using mitcad::drawings::DraftingViewKey;

constexpr double kQuarter = 1.5707963267948966;

bool closeTo(const QPointF& a, const QPointF& b) { return std::hypot(a.x() - b.x(), a.y() - b.y()) < 1e-9; }

// Whether a pixel within 2 of `at` is dark (ink on a light background).
bool inked(const QImage& image, QPoint at) {
  for (int dy = -2; dy <= 2; ++dy) {
    for (int dx = -2; dx <= 2; ++dx) {
      const QPoint q = at + QPoint(dx, dy);
      if (image.rect().contains(q) && qGray(image.pixel(q)) < 160) {
        return true;
      }
    }
  }
  return false;
}

QJsonObject ucsJson(double x, double y, double angle, bool world) {
  return QJsonObject{{QStringLiteral("origin"), QJsonArray{x, y}},
                     {QStringLiteral("angle"), angle},
                     {QStringLiteral("name"), QStringLiteral("Wall")},
                     {QStringLiteral("world"), world},
                     {QStringLiteral("icon"), QJsonObject{{QStringLiteral("shown"), true},
                                                          {QStringLiteral("at_origin"), true}}}};
}

} // namespace

int draftUcsTests() {
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_ucs: %s\n", message);
      ++failures;
    }
  };

  // The answer's UCS, and a point in its coordinates.
  {
    const DraftingUcs ucs = mitcad::drawings::parseDraftingUcs(ucsJson(10.0, 5.0, kQuarter, false));
    check(closeTo(ucs.origin, QPointF(10.0, 5.0)) && ucs.angle == kQuarter && ucs.name == QStringLiteral("Wall"),
          "the UCS's origin, angle and name");
    check(!ucs.world && ucs.iconShown && ucs.iconAtOrigin, "a UCS not the world's, its icon at the origin");
    check(closeTo(ucs.fromWorld(QPointF(10.0, 7.0)), QPointF(2.0, 0.0)), "a point in the UCS's coordinates");
    const DraftingUcs none = mitcad::drawings::parseDraftingUcs(QJsonObject());
    check(none.world && none.iconShown && closeTo(none.fromWorld(QPointF(3.0, 4.0)), QPointF(3.0, 4.0)),
          "no UCS in the answer: the world's");
  }

  // Kept with the tiles of the answer.
  {
    DraftingTiles tiles;
    DraftingViewKey key;
    key.space = QStringLiteral("model");
    key.window = QRectF(0.0, 0.0, 100.0, 100.0);
    key.pixel = 1.0;
    const QJsonObject answer{{QStringLiteral("style"), QStringLiteral("s")},
                             {QStringLiteral("chunks"), QJsonArray()},
                             {QStringLiteral("tiles"), QJsonArray()},
                             {QStringLiteral("ucs"), ucsJson(1.0, 2.0, 0.0, false)}};
    check(tiles.take(key, answer), "the answer taken");
    check(!tiles.ucs().world && closeTo(tiles.ucs().origin, QPointF(1.0, 2.0)), "the tiles keep the answer's UCS");
    tiles.clear();
    check(tiles.ucs().world, "cleared: the world's");
  }

  // Where the icon goes: two pixels a unit, y up.
  {
    const QTransform toDevice(2.0, 0.0, 0.0, -2.0, 100.0, 300.0);
    const QRectF area(0.0, 0.0, 400.0, 400.0);
    DraftingUcs ucs = mitcad::drawings::parseDraftingUcs(ucsJson(50.0, 50.0, 0.0, false));
    std::optional<DraftingUcsIcon> icon = mitcad::drawings::draftingUcsIcon(ucs, toDevice, area);
    check(icon && icon->atOrigin && closeTo(icon->corner, QPointF(200.0, 200.0)), "the icon at the origin");
    check(icon && closeTo(icon->xEnd, QPointF(240.0, 200.0)) && closeTo(icon->yEnd, QPointF(200.0, 160.0)),
          "its x axis to the right, its y axis up");
    // Turned a quarter: x up, y to the left.
    ucs.angle = kQuarter;
    icon = mitcad::drawings::draftingUcsIcon(ucs, toDevice, area);
    check(icon && closeTo(icon->xEnd, QPointF(200.0, 160.0)) && closeTo(icon->yEnd, QPointF(160.0, 200.0)),
          "a turned UCS turns the icon");
    // The origin out of the view: the lower left corner.
    ucs.angle = 0.0;
    ucs.origin = QPointF(1000.0, 1000.0);
    icon = mitcad::drawings::draftingUcsIcon(ucs, toDevice, area);
    check(icon && !icon->atOrigin && closeTo(icon->corner, QPointF(12.0, 388.0)), "the origin out of view: the corner");
    // In the corner by its setting.
    ucs.origin = QPointF(50.0, 50.0);
    ucs.iconAtOrigin = false;
    icon = mitcad::drawings::draftingUcsIcon(ucs, toDevice, area);
    check(icon && !icon->atOrigin, "the icon in the corner by its setting");
    check(mitcad::drawings::draftingUcsIconText(ucs, icon).startsWith(QStringLiteral("in the corner, UCS 50,50")),
          "what the log says of it");
    ucs.iconShown = false;
    icon = mitcad::drawings::draftingUcsIcon(ucs, toDevice, area);
    check(!icon, "the icon off");
    check(mitcad::drawings::draftingUcsIconText(DraftingUcs(), icon) == QStringLiteral("off, world"),
          "the log of the icon off");
  }

  // Painted: its axes in the color given, a square in the world's.
  {
    QImage image(400, 400, QImage::Format_ARGB32);
    image.fill(Qt::white);
    const QTransform toDevice(2.0, 0.0, 0.0, -2.0, 100.0, 300.0);
    const DraftingUcs world;
    const std::optional<DraftingUcsIcon> icon =
        mitcad::drawings::draftingUcsIcon(world, toDevice, QRectF(0.0, 0.0, 400.0, 400.0));
    check(icon && icon->world && icon->atOrigin && closeTo(icon->corner, QPointF(100.0, 300.0)),
          "the world's icon at its origin");
    if (icon) {
      QPainter painter(&image);
      mitcad::drawings::paintDraftingUcsIcon(painter, *icon, QColor(Qt::black));
      painter.end();
    }
    check(inked(image, QPoint(130, 300)), "the x axis painted");
    check(inked(image, QPoint(100, 270)), "the y axis painted");
    // The square's far corner, beyond the cross at the origin.
    check(inked(image, QPoint(106, 294)), "the world's square painted");
    check(!inked(image, QPoint(300, 100)), "nothing far from the icon");
    // Another UCS at the same place: its axes, no square.
    const DraftingUcs other = mitcad::drawings::parseDraftingUcs(ucsJson(0.0, 0.0, 0.0, false));
    const std::optional<DraftingUcsIcon> plain =
        mitcad::drawings::draftingUcsIcon(other, toDevice, QRectF(0.0, 0.0, 400.0, 400.0));
    check(plain && !plain->world && plain->atOrigin, "another UCS's icon at its origin");
    if (plain) {
      image.fill(Qt::white);
      QPainter painter(&image);
      mitcad::drawings::paintDraftingUcsIcon(painter, *plain, QColor(Qt::black));
      painter.end();
    }
    check(inked(image, QPoint(130, 300)), "another UCS's x axis painted");
    check(!inked(image, QPoint(106, 294)), "no square in another UCS's icon");
  }
  return failures;
}
MITCAD_UNIT_TEST(draftUcsTests);
