// SPDX-License-Identifier: MIT
// The Annotations window's Color cell (mitcad#5575,
// view/AnnotationColourCell.hpp): a colour of its own is named and shown
// as a filled square of that colour; Auto is named so, with a square split
// between the dark and the light ink the view chooses from, and a tooltip;
// neither is the dimension's mark (measurementSwatch) that the Name column
// shows. The Auto swatch's frame is the ink that reads on the cell's
// background, on the light and the dark theme (mitcad#5603).
#include "UnitTests.hpp"
#include "framework/Theme.hpp"
#include "view/AnnotationColourCell.hpp"
#include "view/MeasurementDrawing.hpp"

#include <cstdio>
#include <initializer_list>

#include <QColor>
#include <QIcon>
#include <QImage>
#include <QJsonObject>
#include <QPalette>
#include <QPoint>
#include <QTableWidgetItem>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "annotation_colour_cell.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The cell's decoration as an image of 12 by 12 pixels.
QImage decoration(const QTableWidgetItem& item) {
  const QVariant value = item.data(Qt::DecorationRole);
  if (!value.canConvert<QIcon>()) {
    return QImage();
  }
  return value.value<QIcon>().pixmap(12, 12).toImage().convertToFormat(QImage::Format_ARGB32);
}

bool same(QRgb pixel, const QColor& colour) {
  return qAlpha(pixel) == 255 && qRed(pixel) == colour.red() && qGreen(pixel) == colour.green() &&
         qBlue(pixel) == colour.blue();
}

QJsonObject offset(const QString& colour) {
  return QJsonObject{{QStringLiteral("name"), QStringLiteral("Offset1")},
                     {QStringLiteral("kind"), QStringLiteral("offset")},
                     {QStringLiteral("color"), colour}};
}

} // namespace

int annotationColourCellTests() {
  using namespace mitcad;

  // A colour of its own: its name and a square filled with it, at its
  // middle and near its corners (the dimension's mark is a thin line).
  {
    QTableWidgetItem item;
    setAnnotationColourCell(item, offset(QStringLiteral("#d03030")), themePalette(false));
    CHECK(item.text() == QStringLiteral("#d03030"));
    const QImage image = decoration(item);
    CHECK(!image.isNull());
    if (!image.isNull()) {
      const QColor red(QStringLiteral("#d03030"));
      CHECK(same(image.pixel(6, 6), red));
      CHECK(same(image.pixel(3, 3), red));
      CHECK(same(image.pixel(8, 3), red));
      CHECK(same(image.pixel(3, 9), red));
    }
    CHECK(item.toolTip().isEmpty());
  }

  // Auto (no colour, or the model's "auto"): the word, a square of both
  // inks the view chooses from, and a tooltip saying so.
  for (const QString& stored : {QString(), QStringLiteral("auto")}) {
    QTableWidgetItem item;
    setAnnotationColourCell(item, offset(stored), themePalette(false));
    CHECK(item.text() == QStringLiteral("Auto"));
    CHECK(!item.toolTip().isEmpty());
    const QImage image = decoration(item);
    CHECK(!image.isNull());
    if (!image.isNull()) {
      const QColor dark = measurementAutoColor(QColor(Qt::white));
      const QColor light = measurementAutoColor(QColor(Qt::black));
      CHECK(dark != light);
      CHECK(same(image.pixel(3, 3), dark));
      CHECK(same(image.pixel(8, 8), light));
    }
  }

  // Not the kind's mark: the dimension glyph the Name column shows leaves
  // the square's upper part empty, the swatch fills it.
  {
    const QImage mark =
        measurementSwatch(QColor(QStringLiteral("#d03030"))).pixmap(16, 16).toImage().convertToFormat(
            QImage::Format_ARGB32);
    CHECK(qAlpha(mark.pixel(8, 2)) == 0);
    const QImage swatch =
        annotationColourSwatch(QColor(QStringLiteral("#d03030")), QColor(Qt::white)).pixmap(12, 12).toImage().convertToFormat(
            QImage::Format_ARGB32);
    CHECK(qAlpha(swatch.pixel(6, 2)) == 255);
  }

  // The Auto swatch on both themes' cells (mitcad#5603): on the dark theme
  // a near-black frame and half vanished on the cells at about 1.05:1 and
  // left a light triangle that read as a sort arrow. Its frame reads on
  // every cell background of the role table (at least 3:1, Colors rule 5:
  // the lists' Base, their alternate rows' and the dialog's own colour),
  // its halves apart from each other and the half not in the frame's ink
  // apart from the frame, so it reads as a split square; the light theme's
  // frame is the dark ink, as before.
  for (const bool dark : {false, true}) {
    const QPalette palette = themePalette(dark);
    const QColor base = palette.color(QPalette::Base);
    for (const QColor& background : {base, palette.color(QPalette::AlternateBase), palette.color(QPalette::Window)}) {
      const AnnotationAutoSwatchColours colours = annotationAutoSwatchColours(background);
      CHECK(contrastRatio(colours.frame, background) >= 3.0);
      CHECK(contrastRatio(colours.dark, colours.light) >= 3.0);
      CHECK(colours.frame == colours.dark || colours.frame == colours.light);
      const QColor inner = colours.frame == colours.dark ? colours.light : colours.dark;
      CHECK(contrastRatio(inner, colours.frame) >= 3.0);
      CHECK(colours.frame == (dark ? colours.light : colours.dark));
    }
    // The cell as the window makes it: the frame on all four sides, the
    // halves inside it.
    QTableWidgetItem item;
    setAnnotationColourCell(item, offset(QString()), palette);
    const QImage image = decoration(item);
    CHECK(!image.isNull());
    if (!image.isNull()) {
      const AnnotationAutoSwatchColours colours = annotationAutoSwatchColours(base);
      for (const QPoint& edge : {QPoint(6, 0), QPoint(0, 6), QPoint(11, 6), QPoint(6, 11)}) {
        CHECK(same(image.pixel(edge), colours.frame));
        CHECK(contrastRatio(QColor(image.pixel(edge)), base) >= 3.0);
      }
      CHECK(same(image.pixel(3, 3), colours.dark));
      CHECK(same(image.pixel(8, 8), colours.light));
    }
  }

  return failures;
}
MITCAD_UNIT_TEST(annotationColourCellTests);
