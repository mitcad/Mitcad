// SPDX-License-Identifier: MIT
// Plot to the system's printer (mitcad#4756) without a printer: where a
// sheet goes on a page (printing::sheetPlace): at its size from the
// paper's corner on its own paper; fitted and centered on another paper
// (counted as fitted); a sheet plotted fitted to its paper within the
// printer's printable area, centered there, on its own paper not counted as
// fitted, and at its size where the printer has no unprintable margins. A
// fitted A4 plot and an A1 one at 1:1 printed through QPrinter into a PDF
// file: a page each at its sheet's size, none fitted to the paper.
#include "UnitTests.hpp"
#include "printing/PaperPrint.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <QFile>
#include <QMarginsF>
#include <QPointF>
#include <QPrinter>
#include <QRectF>
#include <QRegularExpression>
#include <QSizeF>
#include <QString>
#include <QTemporaryDir>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drafting_print.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::printing;

bool near(double a, double b) { return std::abs(a - b) <= 1e-9 * (1.0 + std::abs(a) + std::abs(b)); }

bool nearRect(const QRectF& r, double x, double y, double w, double h) {
  return near(r.x(), x) && near(r.y(), y) && near(r.width(), w) && near(r.height(), h);
}

void sheetPlaceTests() {
  const QRectF a4(0.0, 0.0, 297.0, 210.0);
  const QMarginsF none(0.0, 0.0, 0.0, 0.0);
  const QMarginsF printer(4.0, 5.0, 6.0, 7.0); // left, top, right, bottom
  bool fitted = true;
  // At its size on its own paper.
  CHECK(nearRect(sheetPlace(QSizeF(297.0, 210.0), a4, printer, false, &fitted), 0.0, 0.0, 297.0, 210.0));
  CHECK(!fitted);
  // Within half a millimeter is its own paper (the paper's rounding).
  CHECK(nearRect(sheetPlace(QSizeF(297.4, 209.6), a4, none, false, &fitted), 0.0, 0.0, 297.4, 209.6));
  CHECK(!fitted);
  // An A1 sheet on A4: fitted to the paper, centered.
  {
    const double scale = std::min(297.0 / 841.0, 210.0 / 594.0);
    const QRectF place = sheetPlace(QSizeF(841.0, 594.0), a4, printer, false, &fitted);
    CHECK(fitted);
    CHECK(near(place.width(), 841.0 * scale) && near(place.height(), 594.0 * scale));
    CHECK(near(place.center().x(), 148.5) && near(place.center().y(), 105.0));
  }
  // A plot fitted to its A4 paper: within the printable area, centered
  // there, not counted as fitted.
  {
    const QRectF place = sheetPlace(QSizeF(297.0, 210.0), a4, printer, true, &fitted);
    CHECK(!fitted);
    const double scale = std::min(287.0 / 297.0, 198.0 / 210.0);
    CHECK(near(place.width(), 297.0 * scale) && near(place.height(), 210.0 * scale));
    CHECK(near(place.center().x(), 4.0 + 287.0 / 2.0) && near(place.center().y(), 5.0 + 198.0 / 2.0));
    CHECK(place.left() >= 4.0 - 1e-9 && place.top() >= 5.0 - 1e-9);
    CHECK(place.right() <= 297.0 - 6.0 + 1e-9 && place.bottom() <= 210.0 - 7.0 + 1e-9);
  }
  // No unprintable margins (a PDF file): at its size.
  CHECK(nearRect(sheetPlace(QSizeF(297.0, 210.0), a4, none, true, &fitted), 0.0, 0.0, 297.0, 210.0));
  CHECK(!fitted);
  // A fitted plot on another paper: within that paper's printable area,
  // counted as fitted.
  {
    const QRectF place = sheetPlace(QSizeF(420.0, 297.0), a4, printer, true, &fitted);
    CHECK(fitted);
    CHECK(place.left() >= 4.0 - 1e-9 && place.right() <= 291.0 + 1e-9);
    CHECK(place.top() >= 5.0 - 1e-9 && place.bottom() <= 203.0 + 1e-9);
  }
  // Margins that leave nothing printable: the paper.
  CHECK(nearRect(sheetPlace(QSizeF(297.0, 210.0), a4, QMarginsF(150.0, 0.0, 150.0, 0.0), true, &fitted), 0.0, 0.0,
                 297.0, 210.0));
}

bool writeSheet(const QString& path, double width, double height) {
  QFile file(path);
  if (!file.open(QIODevice::WriteOnly)) {
    return false;
  }
  const QString svg =
      QStringLiteral("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
                     "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"%1mm\" height=\"%2mm\" viewBox=\"0 0 %1 %2\">\n"
                     "<line x1=\"10\" y1=\"10\" x2=\"%3\" y2=\"10\" fill=\"none\" stroke=\"black\" stroke-width=\"0.35\"/>\n"
                     "</svg>\n")
          .arg(width)
          .arg(height)
          .arg(width - 10.0);
  return file.write(svg.toUtf8()) > 0;
}

// The media boxes of a PDF's pages (points), as Qt writes them.
QVector<QSizeF> mediaBoxes(const QString& path) {
  QVector<QSizeF> out;
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly)) {
    return out;
  }
  const QString text = QString::fromLatin1(file.readAll());
  static const QRegularExpression box(
      QStringLiteral("/MediaBox\\s*\\[\\s*0\\s+0\\s+([0-9.]+)\\s+([0-9.]+)\\s*\\]"));
  for (auto it = box.globalMatch(text); it.hasNext();) {
    const QRegularExpressionMatch m = it.next();
    out << QSizeF(m.captured(1).toDouble(), m.captured(2).toDouble());
  }
  return out;
}

// A page of `mm` size in points, within a point.
bool boxIs(const QSizeF& box, double widthMm, double heightMm) {
  const double k = 72.0 / 25.4;
  return std::abs(box.width() - widthMm * k) <= 1.0 && std::abs(box.height() - heightMm * k) <= 1.0;
}

void plottedPdfTests() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QString fittedA4 = folder.filePath(QStringLiteral("sheet-1.svg"));
  const QString a1 = folder.filePath(QStringLiteral("sheet-2.svg"));
  CHECK(writeSheet(fittedA4, 297.0, 210.0));
  CHECK(writeSheet(a1, 841.0, 594.0));
  QString error;
  QVector<PrintPicture> sheets{svgPicture(fittedA4, &error), svgPicture(a1, &error)};
  CHECK(sheets[0].valid() && sheets[1].valid());
  sheets[0].fitPrintable = true;
  const QString pdf = folder.filePath(QStringLiteral("plotted.pdf"));
  {
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    printer.setOutputFileName(pdf);
    printer.setFullPage(true);
    printer.setPageLayout(sheetLayout(sheets[0].size));
    int fitted = -1;
    CHECK(printSheets(printer, sheets, error, &fitted) == 2);
    CHECK(fitted == 0);
  }
  const QVector<QSizeF> boxes = mediaBoxes(pdf);
  CHECK(boxes.size() == 2);
  CHECK(boxes.size() == 2 && boxIs(boxes[0], 297.0, 210.0));
  CHECK(boxes.size() == 2 && boxIs(boxes[1], 841.0, 594.0));
}

} // namespace

int draftingPrintTests() {
  failures = 0;
  sheetPlaceTests();
  plottedPdfTests();
  return failures;
}
MITCAD_UNIT_TEST(draftingPrintTests);
