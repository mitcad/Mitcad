// SPDX-License-Identifier: MIT
// The Jog panel's figure (mitcad#7240; commands/JogFigure.hpp): a figure
// for each way its Offset is measured, between the surfaces it says, all
// inside its room, painted in light and dark colours.
#include "UnitTests.hpp"
#include "commands/JogFigure.hpp"
#include "framework/NoteFigure.hpp"

#include <cstdio>

#include <QColor>
#include <QImage>
#include <QPainter>
#include <QPointF>
#include <QRectF>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "jog_figure.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::figureLog;
using mitcad::figurePlace;
using mitcad::NoteFigure;
using mitcad::NoteFigureColors;
using mitcad::cmd::jogFigure;

// The offset's distance in the figure: the sheet 10 thick, the step 34.
double height(const QString& measure) {
  const NoteFigure figure = jogFigure(measure);
  return figure.sizes.size() == 1 ? figure.sizes.front().to.y() - figure.sizes.front().from.y() : 0.0;
}

void painted(const NoteFigure& figure, const NoteFigureColors& colors, const QColor& surface) {
  QImage image(400, 200, QImage::Format_RGB32);
  image.fill(surface);
  const QRectF area(10, 10, 380, 180);
  {
    QPainter painter(&image);
    mitcad::paintFigure(painter, area, figure, colors);
  }
  const auto at = [&](const QPointF& p) { return image.pixelColor(figurePlace(p, figure, area).toPoint()); };
  CHECK(at(QPointF(20, 15)) == colors.part);
  CHECK(at(QPointF(55, 32)) == colors.made);
  CHECK(at(QPointF(90, 49)) == colors.made);
  CHECK(at(QPointF(20, 50)) == surface);
}

} // namespace

int jogFigureTests() {
  failures = 0;
  CHECK(height(QStringLiteral("outside")) == 34.0);
  CHECK(height(QStringLiteral("inside")) == 24.0);
  CHECK(height(QStringLiteral("overall")) == 44.0);
  CHECK(jogFigure(QStringLiteral("other")).isEmpty());
  CHECK(figureLog(jogFigure(QStringLiteral("inside"))) == QStringLiteral("inside: Offset"));
  CHECK(jogFigure(QStringLiteral("inside")) != jogFigure(QStringLiteral("overall")));
  const NoteFigureColors light{QColor(230, 230, 232), QColor(120, 190, 130), QColor(20, 20, 20), QColor(90, 90, 90)};
  const NoteFigureColors dark{QColor(60, 60, 64), QColor(60, 140, 80), QColor(240, 240, 240), QColor(170, 170, 170)};
  for (const char* measure : {"outside", "inside", "overall"}) {
    const NoteFigure figure = jogFigure(QString::fromLatin1(measure));
    CHECK(!figure.title.isEmpty());
    for (const NoteFigure::Area& area : figure.areas) {
      for (const QPointF& p : area.outline) {
        CHECK(figure.bounds.contains(p));
      }
    }
    painted(figure, light, QColor(250, 250, 250));
    painted(figure, dark, QColor(30, 30, 32));
  }
  return failures;
}

MITCAD_UNIT_TEST(jogFigureTests);
