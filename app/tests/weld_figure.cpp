// SPDX-License-Identifier: MIT
// The Weld panel's figure and reference values (mitcad#6571, GitHub
// mitcad/Mitcad#1915; commands/WeldFigure.hpp, framework/NoteFigure.hpp):
// the figure painted in light and dark colours; a fillet's Alpha, Beta and
// throat from z1, z2, s, c and h, a groove's angle, n1, n2 and e from s,
// Beta1, Beta2, g1, g2 (mitcad#6702), c and h (mitcad#8210), and their rows,
// with the contour h makes; the gap filled and empty; half of an included
// angle's or a root gap's text; the Welds list's
// size of a fillet with two legs.
#include "UnitTests.hpp"
#include "build/CutListTables.hpp"
#include "commands/WeldFigure.hpp"
#include "framework/NoteFigure.hpp"
#include "framework/NoteTable.hpp"

#include <cmath>
#include <cstdio>
#include <limits>

#include <QColor>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QPainter>
#include <QPointF>
#include <QRectF>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "weld_figure.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::figurePlace;
using mitcad::LengthFormat;
using mitcad::NoteFigure;
using mitcad::NoteFigureColors;
using mitcad::NoteTable;
using namespace mitcad::cmd;

bool nearly(double a, double b) { return std::abs(a - b) < 1e-9; }

QString cell(const NoteTable& table, int line) {
  return line < static_cast<int>(table.lines.size()) ? table.lines.at(line).cells.value(0) : QString();
}

// The groove's figure with a contour, its gap filled or empty, on a surface
// of its theme: the parts and the bead in their colours where nothing else
// is, and lines and labels over them.
void painted(const NoteFigureColors& colors, const QColor& surface, const QString& contour, bool filled) {
  const NoteFigure figure = weldFigure(QStringLiteral("groove"), contour, filled);
  QImage image(448, 324, QImage::Format_RGB32);
  image.fill(surface);
  const QRectF area(image.rect());
  {
    QPainter painter(&image);
    mitcad::paintFigure(painter, area, figure, colors);
  }
  const auto at = [&](double x, double y) {
    return image.pixelColor(figurePlace(QPointF(x, y), figure, area).toPoint());
  };
  CHECK(at(24, 8) == colors.part);
  CHECK(at(100, 5) == colors.part);
  CHECK(at(51, 26) == colors.made);
  // The gap under the root, and the cap over the surface.
  CHECK(at(52, 7) == (filled ? colors.made : surface));
  CHECK(at(60, 33) == (contour == QStringLiteral("convex") ? colors.made : surface));
  CHECK(at(110, 70) == surface);
  int drawn = 0;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      const QColor color = image.pixelColor(x, y);
      drawn += color != surface && color != colors.part && color != colors.made ? 1 : 0;
    }
  }
  CHECK(drawn > 500);
}

void fillets() {
  // The reported sizes: z1 = 6, z2 = 4, s = 1 in a right corner.
  const FilletReference reported = filletReference(6.0, 4.0, 1.0);
  CHECK(std::abs(reported.alpha - 56.309932474020215) < 1e-9);
  CHECK(std::abs(reported.beta - 80.53767779197439) < 1e-9);
  CHECK(nearly(reported.throat, 24.0 / std::sqrt(52.0)));
  const NoteTable table = filletReferenceTable(reported, LengthFormat());
  CHECK(cell(table, 0) == QString::fromUtf8("56.3°"));
  CHECK(cell(table, 1) == QString::fromUtf8("80.5°"));
  CHECK(cell(table, 2) == QString::fromUtf8("3.3\u00a0mm"));
  // Two equal legs, no penetration: as a weld of one leg.
  const FilletReference equal = filletReference(5.0, 5.0, 0.0);
  CHECK(nearly(equal.alpha, 45.0) && nearly(equal.beta, 90.0) && nearly(equal.throat, 5.0 / std::sqrt(2.0)));
  // The bevel ends 4 up the part, s = 2 under it; the face bulges by 1, then
  // it is hollow by 1: an arc of radius 7 over the 7.2 between the toes
  // (mitcad#8210).
  const FilletReference convex = filletReference(6.0, 4.0, 2.0, 90.0, 4.0, 1.0);
  CHECK(std::abs(convex.beta - 63.43494882292201) < 1e-9);
  CHECK(nearly(convex.alpha, reported.alpha));
  CHECK(nearly(convex.throat, 7.0 - std::sqrt(49.0 - 288.0 / std::sqrt(52.0))));
  CHECK(cell(filletReferenceTable(convex, LengthFormat()), 3) == QStringLiteral("Convex"));
  const FilletReference concave = filletReference(6.0, 4.0, 2.0, 90.0, 4.0, -1.0);
  CHECK(nearly(concave.throat, std::sqrt(49.0 + 288.0 / std::sqrt(52.0)) - 7.0));
  CHECK(cell(filletReferenceTable(concave, LengthFormat()), 3) == QStringLiteral("Concave"));
  // A bevel height of 0 is no bevel, whatever the penetration.
  CHECK(nearly(filletReference(6.0, 4.0, 2.0, 90.0, 0.0).beta, 90.0));
  // In a corner of 60 degrees equal legs make an equilateral triangle.
  const FilletReference sharp = filletReference(4.0, 4.0, 0.0, 60.0);
  CHECK(nearly(sharp.alpha, 60.0) && nearly(sharp.beta, 60.0) && nearly(sharp.throat, 2.0 * std::sqrt(3.0)));
  // An inch design shows as much: three decimals.
  LengthFormat inches;
  inches.unit = QStringLiteral("in");
  CHECK(cell(filletReferenceTable(reported, inches), 2) == QString::fromUtf8("0.131\u00a0in"));
  // A field without a value leaves what follows from it open.
  const double none = std::numeric_limits<double>::quiet_NaN();
  CHECK(cell(filletReferenceTable(filletReference(none, 4.0, 1.0), LengthFormat()), 0) == QString::fromUtf8("–"));
}

void grooves() {
  // The reported sizes: s = 8, Beta1 = 30 and Beta2 = 15 degrees.
  const GrooveReference reported = grooveReference(8.0, 30.0, 15.0, 0.0, 0.0);
  CHECK(nearly(reported.angle, 45.0));
  CHECK(nearly(reported.n1, 8.0 / std::sqrt(3.0)) && nearly(reported.n2, 8.0 * (2.0 - std::sqrt(3.0))));
  const NoteTable table = grooveReferenceTable(reported, LengthFormat());
  CHECK(cell(table, 0) == QString::fromUtf8("45.0°"));
  CHECK(cell(table, 1) == QString::fromUtf8("4.6\u00a0mm"));
  CHECK(cell(table, 2) == QString::fromUtf8("2.1\u00a0mm"));
  // Its own root gap with each (mitcad#6702): g1 = 1, g2 = 2.
  const GrooveReference gaps = grooveReference(8.0, 30.0, 15.0, 1.0, 2.0);
  CHECK(nearly(gaps.angle, 45.0));
  CHECK(nearly(gaps.n1, 1.0 + reported.n1) && nearly(gaps.n2, 2.0 + reported.n2));
  const NoteTable opened = grooveReferenceTable(gaps, LengthFormat());
  CHECK(cell(opened, 1) == QString::fromUtf8("5.6\u00a0mm"));
  CHECK(cell(opened, 2) == QString::fromUtf8("4.1\u00a0mm"));
  // Its cap 1 beyond both edges, 1 high: e = n1 + n2 + 2 c (mitcad#8210).
  const GrooveReference capped = grooveReference(6.0, 30.0, 15.0, 1.0, 2.0, 1.0, 1.0);
  CHECK(std::abs(capped.width - 10.07179676972449) < 1e-9);
  CHECK(cell(grooveReferenceTable(capped, LengthFormat()), 3) == QString::fromUtf8("10.1\u00a0mm"));
  CHECK(cell(grooveReferenceTable(capped, LengthFormat()), 4) == QStringLiteral("Convex"));
  const GrooveReference square = grooveReference(8.0, 0.0, 0.0, 1.0, 1.0);
  CHECK(nearly(square.angle, 0.0) && nearly(square.n1, 1.0) && nearly(square.n2, 1.0));
}

// A groove saved with its included angle or with one root gap opens with
// half of it on each side.
void halves() {
  CHECK(halfOf(QStringLiteral("60 deg")) == QStringLiteral("30 deg"));
  CHECK(halfOf(QStringLiteral("45 deg")) == QStringLiteral("22.5 deg"));
  CHECK(halfOf(QStringLiteral("0 deg")) == QStringLiteral("0 deg"));
  CHECK(halfOf(QStringLiteral("2 mm")) == QStringLiteral("1 mm"));
  CHECK(halfOf(QStringLiteral("0.125 in")) == QStringLiteral("0.0625 in"));
  CHECK(halfOf(QStringLiteral("gap")) == QStringLiteral("(gap) / 2"));
  CHECK(halfOf(QStringLiteral("a + 10 deg")) == QStringLiteral("(a + 10 deg) / 2"));
}

// The Welds list's Size: a fillet's one leg, or both where they differ.
void listed() {
  QJsonObject weld{{QStringLiteral("name"), QStringLiteral("Weld1")},
                   {QStringLiteral("kind"), QStringLiteral("fillet")},
                   {QStringLiteral("status"), QStringLiteral("ok")},
                   {QStringLiteral("size"), 6.0},
                   {QStringLiteral("leg2"), 6.0}};
  const auto size = [](const QJsonObject& row) {
    const auto tables = mitcad::build::weldsTables(QJsonArray{row});
    return tables.isEmpty() || tables.first().rows.isEmpty() ? QString() : tables.first().rows.first().value(5);
  };
  CHECK(size(weld) == QStringLiteral("6.0"));
  weld.insert(QStringLiteral("leg2"), 4.0);
  CHECK(size(weld) == QString::fromUtf8("6.0 × 4.0"));
}

} // namespace

int weldFigureTests() {
  failures = 0;
  painted({QColor(230, 230, 232), QColor(120, 190, 130), QColor(20, 20, 20), QColor(90, 90, 90)}, QColor(250, 250, 250),
          QStringLiteral("flush"), true);
  painted({QColor(60, 60, 64), QColor(60, 140, 80), QColor(240, 240, 240), QColor(170, 170, 170)}, QColor(30, 30, 32),
          QStringLiteral("convex"), false);
  fillets();
  grooves();
  halves();
  listed();
  return failures;
}

MITCAD_UNIT_TEST(weldFigureTests);
