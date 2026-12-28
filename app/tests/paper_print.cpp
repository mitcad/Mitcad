// SPDX-License-Identifier: MIT
// File › Print (mitcad#1089) through QPrinter into PDF files, no printer:
// a two-sheet drawing gives two pages at the sheets' sizes (and its page
// range one of them); a 300 x 200 mm sketch at 1:1 on A4 gives two tiles,
// with overlapping sources, alignment marks at the same places of the
// picture on both and a 100 mm line 100 mm long on the page (1e-6 mm in the
// page's coordinates, painted on a device that records the lines); fit to
// page gives one page; the orientation chosen for each. mitcad#1156: an
// empty sketch prints nothing; the page range of the panel's paper mapped
// onto another paper's pages; the paper remembered by its key whatever the
// language's name for it. mitcad#1308: a sketch fitted to its page keeps
// its constraint symbols whole inside the page's area. mitcad#2095: lists
// as pages with shared columns and continued captions (the Keyboard and
// Mouse Overview's cheat sheet) on a paged device that records the texts
// and pages, the BUILD lists' pages as before, the list PDF's paper (A4,
// Letter), and the cheat sheet's paper from File › Print's. mitcad#4582: a
// sheet on a printer's paper keeps its size on paper of its size in either
// orientation and on a larger paper, a smaller paper scales it, and the
// question before printing names those pages with their scale.
#include "UnitTests.hpp"
#include "build/ListPages.hpp"
#include "printing/PaperPrint.hpp"
#include "printing/SketchPicture.hpp"

#include <algorithm>
#include <atomic>
#include <climits>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <initializer_list>
#include <memory>
#include <tuple>
#include <utility>
#include <vector>

#include <QColor>
#include <QCoreApplication>
#include <QFile>
#include <QFont>
#include <QFontMetricsF>
#include <QImage>
#include <QLineF>
#include <QLocale>
#include <QPageRanges>
#include <QPaintDevice>
#include <QPaintEngine>
#include <QPainter>
#include <QPainterPath>
#include <QPdfWriter>
#include <QPen>
#include <QTextItem>
#include <QPixmap>
#include <QPointF>
#include <QPrinter>
#include <QRectF>
#include <QRegularExpression>
#include <QSize>
#include <QElapsedTimer>
#include <QSizeF>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QThread>
#include <QTimer>
#include <QTranslator>
#include <QVector>
#include <QPageLayout>
#include <QPageSize>
#include <QMarginsF>
#include <QTransform>

#include "sketch/SketchModel.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "paper_print.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::printing;
namespace sk = mitcad::sketch;

bool near(double a, double b, double tolerance) { return std::abs(a - b) <= tolerance; }

constexpr double kPointsPerMm = 72.0 / 25.4;

// A PDF's pages and their media boxes (points), as Qt writes them: each
// page's dictionary in plain text.
struct PdfPages {
  int count = 0;
  std::vector<QSizeF> boxes;
};

PdfPages pdfPages(const QString& path) {
  PdfPages out;
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly)) {
    return out;
  }
  const QString text = QString::fromLatin1(file.readAll());
  static const QRegularExpression page(QStringLiteral("/Type\\s*/Page(?![A-Za-z])"));
  for (auto it = page.globalMatch(text); it.hasNext(); it.next()) {
    ++out.count;
  }
  static const QRegularExpression box(
      QStringLiteral("/MediaBox\\s*\\[\\s*0\\s+0\\s+([0-9.]+)\\s+([0-9.]+)\\s*\\]"));
  for (auto it = box.globalMatch(text); it.hasNext();) {
    const QRegularExpressionMatch m = it.next();
    out.boxes.emplace_back(m.captured(1).toDouble(), m.captured(2).toDouble());
  }
  return out;
}

// A page of `mm` size in points, within a point (Qt rounds its media boxes).
bool boxIs(const PdfPages& pages, std::size_t index, double widthMm, double heightMm) {
  return index < pages.boxes.size() && near(pages.boxes[index].width(), widthMm * kPointsPerMm, 1.0) &&
         near(pages.boxes[index].height(), heightMm * kPointsPerMm, 1.0);
}

// A paint device that records the lines painted on it in its pixels.
class RecordingEngine : public QPaintEngine {
public:
  RecordingEngine() : QPaintEngine(QPaintEngine::AllFeatures) {}
  bool begin(QPaintDevice*) override { return true; }
  bool end() override { return true; }
  void updateState(const QPaintEngineState& changed) override {
    if (changed.state() & QPaintEngine::DirtyTransform) {
      m_transform = changed.transform();
    }
  }
  using QPaintEngine::drawLines;
  void drawLines(const QLineF* lines, int count) override {
    for (int i = 0; i < count; ++i) {
      recorded.push_back(m_transform.map(lines[i]));
    }
  }
  using QPaintEngine::drawPolygon;
  void drawPolygon(const QPointF*, int, PolygonDrawMode) override {}
  void drawPath(const QPainterPath&) override {}
  void drawPixmap(const QRectF&, const QPixmap&, const QRectF&) override {}
  Type type() const override { return QPaintEngine::User; }

  std::vector<QLineF> recorded;

private:
  QTransform m_transform;
};

class RecordingDevice : public QPaintDevice {
public:
  RecordingDevice(int dpi, const QSizeF& mm) : m_dpi(dpi), m_mm(mm) {}
  QPaintEngine* paintEngine() const override { return &m_engine; }
  const std::vector<QLineF>& lines() const { return m_engine.recorded; }

protected:
  int metric(PaintDeviceMetric which) const override {
    switch (which) {
    case PdmWidth:
      return static_cast<int>(std::ceil(m_mm.width() * m_dpi / 25.4));
    case PdmHeight:
      return static_cast<int>(std::ceil(m_mm.height() * m_dpi / 25.4));
    case PdmWidthMM:
      return static_cast<int>(std::ceil(m_mm.width()));
    case PdmHeightMM:
      return static_cast<int>(std::ceil(m_mm.height()));
    case PdmDpiX:
    case PdmDpiY:
    case PdmPhysicalDpiX:
    case PdmPhysicalDpiY:
      return m_dpi;
    case PdmDepth:
      return 32;
    case PdmNumColors:
      return INT_MAX;
    case PdmDevicePixelRatio:
      return 1;
    case PdmDevicePixelRatioScaled:
      return static_cast<int>(QPaintDevice::devicePixelRatioFScale());
    default:
      return QPaintDevice::metric(which);
    }
  }

private:
  int m_dpi;
  QSizeF m_mm;
  mutable RecordingEngine m_engine;
};

// A text painted: the page (from 1), where its baseline starts in the
// device's pixels, and the text.
struct PaintedText {
  int page = 1;
  QPointF at;
  QString text;
};

// A paint engine that records the texts painted and the pages begun.
class TextRecordingEngine : public QPaintEngine {
public:
  TextRecordingEngine() : QPaintEngine(QPaintEngine::AllFeatures) {}
  bool begin(QPaintDevice*) override { return true; }
  bool end() override { return true; }
  void updateState(const QPaintEngineState& changed) override {
    if (changed.state() & QPaintEngine::DirtyTransform) {
      m_transform = changed.transform();
    }
  }
  using QPaintEngine::drawLines;
  void drawLines(const QLineF*, int) override {}
  using QPaintEngine::drawPolygon;
  void drawPolygon(const QPointF*, int, PolygonDrawMode) override {}
  void drawPath(const QPainterPath&) override {}
  void drawPixmap(const QRectF&, const QPixmap&, const QRectF&) override {}
  void drawTextItem(const QPointF& p, const QTextItem& item) override {
    texts.push_back({page, m_transform.map(p), item.text()});
  }
  Type type() const override { return QPaintEngine::User; }

  std::vector<PaintedText> texts;
  int page = 1;

private:
  QTransform m_transform;
};

// A paged device (a PDF writer that writes nothing) of `mm` size at `dpi`
// whose painting and pages are recorded.
class RecordingPagedDevice : public QPdfWriter {
public:
  RecordingPagedDevice(const QString& path, int dpi, const QSizeF& mm) : QPdfWriter(path), m_dpi(dpi), m_mm(mm) {}
  QPaintEngine* paintEngine() const override { return &m_engine; }
  bool newPage() override {
    ++m_engine.page;
    return true;
  }
  const std::vector<PaintedText>& texts() const { return m_engine.texts; }
  int pages() const { return m_engine.page; }

protected:
  int metric(PaintDeviceMetric which) const override {
    switch (which) {
    case PdmWidth:
      return static_cast<int>(std::floor(m_mm.width() * m_dpi / 25.4));
    case PdmHeight:
      return static_cast<int>(std::floor(m_mm.height() * m_dpi / 25.4));
    case PdmWidthMM:
      return static_cast<int>(m_mm.width());
    case PdmHeightMM:
      return static_cast<int>(m_mm.height());
    case PdmDpiX:
    case PdmDpiY:
    case PdmPhysicalDpiX:
    case PdmPhysicalDpiY:
      return m_dpi;
    case PdmDepth:
      return 32;
    case PdmNumColors:
      return INT_MAX;
    case PdmDevicePixelRatio:
      return 1;
    case PdmDevicePixelRatioScaled:
      return static_cast<int>(QPaintDevice::devicePixelRatioFScale());
    default:
      return QPaintDevice::metric(which);
    }
  }

private:
  int m_dpi;
  QSizeF m_mm;
  mutable TextRecordingEngine m_engine;
};

// A sketch of a 300 x 200 mm rectangle from the origin and a 100 mm line
// across it, from (20, 100) to (120, 100).
sk::SketchModel templateSketch() {
  sk::SketchModel model;
  model.name = QStringLiteral("Sketch1");
  const sk::V2 corners[] = {{0, 0}, {300, 0}, {300, 200}, {0, 200}, {20, 100}, {120, 100}};
  for (int i = 0; i < 6; ++i) {
    sk::PointData p;
    p.id = QStringLiteral("p%1").arg(i + 1);
    p.at = corners[i];
    model.points.push_back(p);
  }
  const int ends[][2] = {{0, 1}, {1, 2}, {2, 3}, {3, 0}, {4, 5}};
  int n = 0;
  for (const auto& end : ends) {
    sk::CurveData c;
    c.id = QStringLiteral("c%1").arg(++n);
    c.type = QStringLiteral("line");
    c.curve = sk::Curve2::line(corners[end[0]], corners[end[1]]);
    c.start = QStringLiteral("p%1").arg(end[0] + 1);
    c.end = QStringLiteral("p%1").arg(end[1] + 1);
    c.points = QStringList{c.start, c.end};
    model.curves.push_back(c);
  }
  return model;
}

void tilePlanTests() {
  // A4 portrait with 10 mm margins: 190 x 277 mm to print on.
  const QSizeF printable = printableSize(pictureLayout(QPageSize::A4, QPageLayout::Portrait));
  CHECK(near(printable.width(), 190.0, 1e-6) && near(printable.height(), 277.0, 1e-6));
  const PrintPlan tiles = planActual(QSizeF(304.0, 204.0), printable);
  CHECK(tiles.pageCount() == 2 && tiles.rows == 1 && tiles.columns == 2);
  CHECK(near(tiles.overlap, kTileOverlap, 1e-12) && near(tiles.scale, 1.0, 1e-12));
  if (tiles.pageCount() != 2) {
    return;
  }
  const PrintPage& first = tiles.pages[0];
  const PrintPage& second = tiles.pages[1];
  CHECK(first.source == QRectF(0.0, 0.0, 190.0, 204.0));
  CHECK(second.source == QRectF(180.0, 0.0, 124.0, 204.0));
  CHECK(first.label == QStringLiteral("Row 1, column 1 (page 1 of 2)"));
  CHECK(second.label == QStringLiteral("Row 1, column 2 (page 2 of 2)"));
  // Under the label band, at the page's left edge.
  CHECK(first.area == QRectF(0.0, kLabelBand, 190.0, 204.0));
  CHECK(second.toPage.map(QPointF(180.0, 0.0)) == QPointF(0.0, kLabelBand));
  // The crosses of the overlap come out at the same places of the picture
  // on both pages, and both pages show both edges of it.
  CHECK(first.marks.size() == 4 && second.marks.size() == 4);
  for (std::size_t i = 0; i < first.marks.size() && i < second.marks.size(); ++i) {
    const QPointF a = first.toPage.inverted().map(first.marks[i]);
    const QPointF b = second.toPage.inverted().map(second.marks[i]);
    CHECK(near(a.x(), b.x(), 1e-9) && near(a.y(), b.y(), 1e-9));
    CHECK(a.x() >= 180.0 - 1e-9 && a.x() <= 190.0 + 1e-9);
  }
  CHECK(first.guides.size() == 2 && second.guides.size() == 2);
  // Landscape: two rows of two.
  const QSizeF wide = printableSize(pictureLayout(QPageSize::A4, QPageLayout::Landscape));
  const PrintPlan four = planActual(QSizeF(304.0, 204.0), wide);
  CHECK(four.pageCount() == 4 && four.rows == 2 && four.columns == 2);
  CHECK(bestOrientation(PrintScale::Actual, QSizeF(304.0, 204.0), QPageSize::A4) == QPageLayout::Portrait);
  // A picture that fits: one page, in its middle.
  const PrintPlan one = planActual(QSizeF(100.0, 50.0), printable);
  CHECK(one.pageCount() == 1 && one.pages[0].label.isEmpty());
  CHECK(one.pages[0].area == QRectF(45.0, 113.5, 100.0, 50.0));
  // Fit to page: one page, landscape the larger.
  const PrintPlan fit = planFit(QSizeF(304.0, 204.0), wide);
  CHECK(fit.pageCount() == 1 && near(fit.scale, 277.0 / 304.0, 1e-12));
  CHECK(bestOrientation(PrintScale::Fit, QSizeF(304.0, 204.0), QPageSize::A4) == QPageLayout::Landscape);
}

void sketchTileTests() {
  const PrintPicture picture = sketchPicture(templateSketch(), SketchPrintOptions());
  // The sketch and its 2 mm margin.
  CHECK(near(picture.size.width(), 300.0 + 2.0 * kSketchMargin, 1e-9));
  CHECK(near(picture.size.height(), 200.0 + 2.0 * kSketchMargin, 1e-9));
  CHECK(picture.name == QStringLiteral("Sketch1"));
  const QSizeF printable = printableSize(pictureLayout(QPageSize::A4, QPageLayout::Portrait));
  const PrintPlan tiles = planActual(picture.size, printable);
  CHECK(tiles.pageCount() == 2);
  if (tiles.pageCount() != 2) {
    return;
  }
  // The first tile painted at 1200 dpi: the 100 mm line is 100 mm long on
  // the page, at (22, 108) to (122, 108) of the printable area (the margin,
  // the label band, the picture's top 202 mm above the line).
  const int dpi = 1200;
  const double pixelsPerMm = dpi / 25.4;
  RecordingDevice device(dpi, printable);
  QPainter painter(&device);
  paintPage(painter, pixelsPerMm, tiles, tiles.pages[0], picture);
  painter.end();
  bool found = false;
  for (const QLineF& line : device.lines()) {
    const QLineF mm(line.p1() / pixelsPerMm, line.p2() / pixelsPerMm);
    if (!near(mm.p1().y(), kLabelBand + 102.0, 1e-3) || !near(mm.p2().y(), kLabelBand + 102.0, 1e-3)) {
      continue;
    }
    found = true;
    CHECK(near(mm.length(), 100.0, 1e-6));
    CHECK(near(mm.p1().x(), 22.0, 1e-6) && near(mm.p2().x(), 122.0, 1e-6));
    CHECK(near(mm.p1().y(), kLabelBand + 102.0, 1e-6) && near(mm.p2().y(), kLabelBand + 102.0, 1e-6));
  }
  CHECK(found);
  // The rectangle's lower edge runs over both tiles: on the second it starts
  // 180 mm further left (the first tile's width less the overlap).
  RecordingDevice second(dpi, printable);
  QPainter secondPainter(&second);
  paintPage(secondPainter, pixelsPerMm, tiles, tiles.pages[1], picture);
  secondPainter.end();
  bool edge = false;
  for (const QLineF& line : second.lines()) {
    const QLineF mm(line.p1() / pixelsPerMm, line.p2() / pixelsPerMm);
    if (near(mm.p1().y(), kLabelBand + 202.0, 1e-6) && near(mm.p2().y(), kLabelBand + 202.0, 1e-6) &&
        near(mm.length(), 300.0, 1e-6)) {
      edge = true;
      CHECK(near(mm.p1().x(), 2.0 - 180.0, 1e-6));
    }
  }
  CHECK(edge);
}

void sketchPdfTests() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const PrintPicture picture = sketchPicture(templateSketch(), SketchPrintOptions());
  const QString tiled = folder.filePath(QStringLiteral("tiled.pdf"));
  {
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    printer.setOutputFileName(tiled);
    printer.setPageLayout(pictureLayout(QPageSize::A4, QPageLayout::Portrait));
    QString error;
    CHECK(printPicture(printer, picture, PrintScale::Actual, error) == 2);
    CHECK(error.isEmpty());
  }
  const PdfPages tiles = pdfPages(tiled);
  CHECK(tiles.count == 2);
  CHECK(boxIs(tiles, 0, 210.0, 297.0) && boxIs(tiles, 1, 210.0, 297.0));
  const QString fitted = folder.filePath(QStringLiteral("fit.pdf"));
  {
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    printer.setOutputFileName(fitted);
    printer.setPageLayout(pictureLayout(QPageSize::A4, QPageLayout::Landscape));
    QString error;
    CHECK(printPicture(printer, picture, PrintScale::Fit, error) == 1);
  }
  const PdfPages fit = pdfPages(fitted);
  CHECK(fit.count == 1);
  CHECK(boxIs(fit, 0, 297.0, 210.0));
  // Dimensions and constraints are off unless asked for; with constraints
  // the picture grows by the symbols only where they stand.
  sk::SketchModel constrained = templateSketch();
  sk::ConstraintData horizontal;
  horizontal.id = QStringLiteral("k1");
  horizontal.type = QStringLiteral("horizontal");
  horizontal.refs = QStringList{QStringLiteral("c5")};
  constrained.constraints.push_back(horizontal);
  SketchPrintOptions withConstraints;
  withConstraints.constraints = true;
  CHECK(sketchPicture(constrained, SketchPrintOptions()).size == picture.size);
  CHECK(sketchPicture(constrained, withConstraints).size == picture.size);
  CHECK(!printsConstraint(QStringLiteral("coincident")) && printsConstraint(QStringLiteral("horizontal")));
}

// A sketch fitted to its page keeps its symbols at their paper size and
// whole (mitcad#1308): a 400 x 200 mm rectangle with Horizontal on its top
// line and Vertical on its right one, fitted to A4 portrait (a scale under
// a half) and painted into an image. Everything drawn lies inside the
// page's area, so the clip cuts nothing; the boxes' far sides stand 1.5 +
// 2.8 mm beyond the right and top lines on paper, each side drawn whole.
void fitSymbolTests() {
  sk::SketchModel model;
  model.name = QStringLiteral("Wide");
  const sk::V2 corners[] = {{0, 0}, {400, 0}, {400, 200}, {0, 200}};
  for (int i = 0; i < 4; ++i) {
    sk::PointData p;
    p.id = QStringLiteral("p%1").arg(i + 1);
    p.at = corners[i];
    model.points.push_back(p);
  }
  for (int i = 0; i < 4; ++i) {
    sk::CurveData c;
    c.id = QStringLiteral("c%1").arg(i + 1);
    c.type = QStringLiteral("line");
    c.curve = sk::Curve2::line(corners[i], corners[(i + 1) % 4]);
    c.start = QStringLiteral("p%1").arg(i + 1);
    c.end = QStringLiteral("p%1").arg((i + 1) % 4 + 1);
    c.points = QStringList{c.start, c.end};
    model.curves.push_back(c);
  }
  sk::ConstraintData horizontal;
  horizontal.id = QStringLiteral("k1");
  horizontal.type = QStringLiteral("horizontal");
  horizontal.refs = QStringList{QStringLiteral("c3")}; // the top line
  model.constraints.push_back(horizontal);
  sk::ConstraintData vertical;
  vertical.id = QStringLiteral("k2");
  vertical.type = QStringLiteral("vertical");
  vertical.refs = QStringList{QStringLiteral("c2")}; // the right line
  model.constraints.push_back(vertical);
  SketchPrintOptions options;
  options.constraints = true;
  const PrintPicture picture = sketchPicture(model, options);
  CHECK(picture.valid());
  // At 1:1 the picture is its 1:1 extent.
  CHECK(picture.extentAt(1.0) == QRectF(QPointF(0.0, 0.0), picture.size));
  const QSizeF printable = printableSize(pictureLayout(QPageSize::A4, QPageLayout::Portrait));
  const PrintPlan fit = plan(PrintScale::Fit, picture, printable);
  CHECK(fit.pageCount() == 1 && fit.scale > 0.4 && fit.scale < 0.5);
  if (fit.pageCount() != 1) {
    return;
  }
  const PrintPage& page = fit.pages[0];
  CHECK(page.area.left() >= -1e-9 && page.area.top() >= -1e-9);
  CHECK(page.area.right() <= printable.width() + 1e-9 && page.area.bottom() <= printable.height() + 1e-9);
  // Wider than tall: the page's width is filled.
  CHECK(near(page.area.width(), printable.width(), 1e-6));

  const double pixelsPerMm = 8.0;
  const QSize pixels(static_cast<int>(std::ceil(printable.width() * pixelsPerMm)),
                     static_cast<int>(std::ceil(printable.height() * pixelsPerMm)));
  QImage printed(pixels, QImage::Format_RGB32);
  printed.fill(Qt::white);
  {
    QPainter painter(&printed);
    paintPage(painter, pixelsPerMm, fit, page, picture);
  }
  // The same without the page's clip.
  QImage whole(pixels, QImage::Format_RGB32);
  whole.fill(Qt::white);
  {
    QPainter painter(&whole);
    painter.scale(pixelsPerMm, pixelsPerMm);
    painter.setTransform(page.toPage, true);
    picture.paint(painter, fit.scale);
  }
  CHECK(printed == whole);

  // The dark pixels per column and row, and where the drawing reaches.
  std::vector<int> columns(static_cast<std::size_t>(pixels.width()), 0);
  std::vector<int> rows(static_cast<std::size_t>(pixels.height()), 0);
  int left = pixels.width();
  int right = -1;
  int top = pixels.height();
  int bottom = -1;
  for (int y = 0; y < whole.height(); ++y) {
    for (int x = 0; x < whole.width(); ++x) {
      if (qGray(whole.pixel(x, y)) < 128) {
        ++columns[static_cast<std::size_t>(x)];
        ++rows[static_cast<std::size_t>(y)];
        left = std::min(left, x);
        right = std::max(right, x);
        top = std::min(top, y);
        bottom = std::max(bottom, y);
      }
    }
  }
  CHECK(right >= 0);
  if (right < 0) {
    return;
  }
  // Inside the page's area, a pixel's rounding aside.
  CHECK(left >= std::floor(page.area.left() * pixelsPerMm) && right <= std::ceil(page.area.right() * pixelsPerMm));
  CHECK(top >= std::floor(page.area.top() * pixelsPerMm) && bottom <= std::ceil(page.area.bottom() * pixelsPerMm));
  // The rectangle's right line: the last column dark over half its height;
  // its top line the first row dark over half its width.
  const double tall = 200.0 * fit.scale * pixelsPerMm;
  const double wide = 400.0 * fit.scale * pixelsPerMm;
  int rightLine = -1;
  for (int x = 0; x < pixels.width(); ++x) {
    if (columns[static_cast<std::size_t>(x)] > tall / 2.0) {
      rightLine = x;
    }
  }
  int topLine = -1;
  for (int y = pixels.height() - 1; y >= 0; --y) {
    if (rows[static_cast<std::size_t>(y)] > wide / 2.0) {
      topLine = y;
    }
  }
  CHECK(rightLine >= 0 && topLine >= 0);
  // From the line's outer edge (0.35 mm wide) to the box's (0.18 mm): 4.3
  // mm less half the one plus half the other, as at 1:1.
  const double expected = 1.5 + 2.8 - 0.35 / 2.0 + 0.18 / 2.0;
  CHECK(near((right - rightLine) / pixelsPerMm, expected, 0.3));
  CHECK(near((topLine - top) / pixelsPerMm, expected, 0.3));
  // The boxes' far sides drawn whole: 2.8 mm of dark pixels in the right
  // box's last column and the top box's first row.
  CHECK(columns[static_cast<std::size_t>(right)] >= 2.5 * pixelsPerMm);
  CHECK(rows[static_cast<std::size_t>(top)] >= 2.5 * pixelsPerMm);
}

// A fresh sketch prints nothing, not a blank page of its margins
// (mitcad#1156): no picture, "There is nothing to print.", no file.
void emptySketchTests() {
  const PrintPicture empty = sketchPicture(sk::SketchModel{}, SketchPrintOptions());
  CHECK(!empty.valid());
  CHECK(!sketchPrintsAnything(sk::SketchModel{}));
  // The origin and an axis's line, as a new sketch has them: still nothing.
  sk::SketchModel axes;
  sk::PointData origin;
  origin.id = QStringLiteral("p1");
  origin.fixed = true;
  axes.points.push_back(origin);
  sk::PointData axisEnd;
  axisEnd.id = QStringLiteral("p2");
  axisEnd.at = {50.0, 0.0};
  axisEnd.axis = QStringLiteral("x");
  axes.points.push_back(axisEnd);
  sk::CurveData axis;
  axis.id = QStringLiteral("c1");
  axis.type = QStringLiteral("line");
  axis.axis = QStringLiteral("x");
  axis.curve = sk::Curve2::line(origin.at, axisEnd.at);
  axis.start = origin.id;
  axis.end = axisEnd.id;
  axis.points = QStringList{axis.start, axis.end};
  axes.curves.push_back(axis);
  CHECK(!sketchPrintsAnything(axes));
  CHECK(!sketchPicture(axes, SketchPrintOptions(), {}).valid());
  // A lone point prints its cross; a rectangle its lines.
  sk::SketchModel lone;
  sk::PointData point;
  point.id = QStringLiteral("p1");
  point.at = {5.0, 5.0};
  lone.points.push_back(point);
  CHECK(sketchPrintsAnything(lone) && sketchPicture(lone, SketchPrintOptions()).valid());
  CHECK(sketchPrintsAnything(templateSketch()));
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QString path = folder.filePath(QStringLiteral("empty.pdf"));
  for (const PrintScale scale : {PrintScale::Actual, PrintScale::Fit}) {
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    printer.setOutputFileName(path);
    printer.setPageLayout(pictureLayout(QPageSize::A4, QPageLayout::Portrait));
    QString error;
    CHECK(printPicture(printer, empty, scale, error) == -1);
    CHECK(error == QStringLiteral("There is nothing to print."));
  }
  CHECK(!QFile::exists(path));
}

// The print dialog's page range counts the Print panel's pages; when the
// dialog changes the paper, it picks the pages that show those pages' parts
// of the picture (mitcad#1156).
void pageRangeMapTests() {
  const QSizeF picture(304.0, 204.0);
  // A4 portrait: x 0-190 and 180-304, one row.
  const PrintPlan a4 = planActual(picture, printableSize(pictureLayout(QPageSize::A4, QPageLayout::Portrait)));
  CHECK(a4.pageCount() == 2);
  // The same paper: the same pages.
  CHECK(mapPages(a4, {1}, a4) == std::vector<int>{1});
  CHECK(mapPages(a4, {2}, a4) == std::vector<int>{2});
  CHECK(mapPages(a4, {1, 2}, a4) == (std::vector<int>{1, 2}));
  // A3 landscape: all on one page.
  const PrintPlan a3 = planActual(picture, printableSize(pictureLayout(QPageSize::A3, QPageLayout::Landscape)));
  CHECK(a3.pageCount() == 1);
  CHECK(mapPages(a4, {2}, a3) == std::vector<int>{1});
  // A4 landscape: two rows of x 0-277 and 267-304. Page 1's part (x 0-190)
  // is in the first column of both rows; page 2's (x 180-304) needs both
  // columns.
  const PrintPlan wide = planActual(picture, printableSize(pictureLayout(QPageSize::A4, QPageLayout::Landscape)));
  CHECK(wide.pageCount() == 4 && wide.rows == 2 && wide.columns == 2);
  CHECK(mapPages(a4, {1}, wide) == (std::vector<int>{1, 3}));
  CHECK(mapPages(a4, {2}, wide) == (std::vector<int>{1, 2, 3, 4}));
  // And back: the first column of landscape (x 0-277) needs both portrait
  // pages, the second (x 267-304) only the second.
  CHECK(mapPages(wide, {2}, a4) == std::vector<int>{2});
  CHECK(mapPages(wide, {1, 3}, a4) == (std::vector<int>{1, 2}));
  // Fit to page: one page whatever the paper.
  const PrintPlan fit = planFit(picture, printableSize(pictureLayout(QPageSize::A3, QPageLayout::Landscape)));
  CHECK(mapPages(planFit(picture, a4.printable), {1}, fit) == std::vector<int>{1});
  // Pages the plan does not have are left out.
  CHECK(mapPages(a4, {3}, a3).empty());

  // Printed: page 2 of the A4 tiles, the dialog's paper A3 landscape. The
  // range of the panel's plan prints the one A3 page; without that plan the
  // range is refused, as page 2 of one page.
  const PrintPicture sketch = sketchPicture(templateSketch(), SketchPrintOptions());
  CHECK(sketch.size == picture);
  QTemporaryDir folder;
  CHECK(folder.isValid());
  QPageRanges second;
  second.addPage(2);
  const QString mapped = folder.filePath(QStringLiteral("mapped.pdf"));
  {
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    printer.setOutputFileName(mapped);
    printer.setPageLayout(pictureLayout(QPageSize::A3, QPageLayout::Landscape));
    printer.setPrintRange(QPrinter::PageRange);
    printer.setPageRanges(second);
    QString error;
    CHECK(printPicture(printer, sketch, PrintScale::Actual, error, &a4) == 1);
    CHECK(error.isEmpty());
  }
  const PdfPages one = pdfPages(mapped);
  CHECK(one.count == 1);
  CHECK(boxIs(one, 0, 420.0, 297.0));
  {
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    printer.setOutputFileName(folder.filePath(QStringLiteral("refused.pdf")));
    printer.setPageLayout(pictureLayout(QPageSize::A3, QPageLayout::Landscape));
    printer.setPrintRange(QPrinter::PageRange);
    printer.setPageRanges(second);
    QString error;
    CHECK(printPicture(printer, sketch, PrintScale::Actual, error) == -1);
    CHECK(error.contains(QStringLiteral("none of the 1 page")));
  }
  // The paper kept: the range's own page.
  const QString kept = folder.filePath(QStringLiteral("kept.pdf"));
  {
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    printer.setOutputFileName(kept);
    printer.setPageLayout(pictureLayout(QPageSize::A4, QPageLayout::Portrait));
    printer.setPrintRange(QPrinter::PageRange);
    printer.setPageRanges(second);
    QString error;
    CHECK(printPicture(printer, sketch, PrintScale::Actual, error, &a4) == 1);
  }
  CHECK(pdfPages(kept).count == 1);
}

// A translator that names every paper otherwise, as another language does.
class RenamingTranslator : public QTranslator {
public:
  bool isEmpty() const override { return false; }
  QString translate(const char* context, const char* source, const char*, int) const override {
    if (context != nullptr && source != nullptr && std::strcmp(context, "QPageSize") == 0) {
      return QStringLiteral("Paper ") + QString::fromLatin1(source);
    }
    return QString();
  }
};

// The Print panel remembers its paper by the paper's key, not by the name
// the UI shows, which changes with its language (mitcad#1156).
void paperSettingTests() {
  const std::vector<QPageSize::PageSizeId> papers{QPageSize::A4, QPageSize::A3, QPageSize::Letter};
  const QString saved = paperSetting(QPageSize::Letter);
  CHECK(saved == QStringLiteral("Letter"));
  CHECK(paperFromSetting(saved, papers, QPageSize::A4) == QPageSize::Letter);
  const QString shown = QPageSize::name(QPageSize::Letter);
  RenamingTranslator renaming;
  CHECK(QCoreApplication::installTranslator(&renaming));
  CHECK(QPageSize::name(QPageSize::Letter) != shown);
  CHECK(paperSetting(QPageSize::Letter) == saved);
  CHECK(paperFromSetting(saved, papers, QPageSize::A4) == QPageSize::Letter);
  // A display name remembered before, in the language shown: still found.
  CHECK(paperFromSetting(QPageSize::name(QPageSize::A3), papers, QPageSize::A4) == QPageSize::A3);
  QCoreApplication::removeTranslator(&renaming);
  // None or another paper: the fallback.
  CHECK(paperFromSetting(QString(), papers, QPageSize::A4) == QPageSize::A4);
  CHECK(paperFromSetting(QStringLiteral("B5"), papers, QPageSize::Letter) == QPageSize::Letter);
}

// Three groups of 50 rows each, keys of different widths per group, as the
// cheat sheet's tables (mitcad#2095).
QVector<mitcad::build::ListTable> cheatTables() {
  QVector<mitcad::build::ListTable> tables;
  const QStringList columns{QStringLiteral("Keys"), QStringLiteral("Does")};
  for (int t = 0; t < 3; ++t) {
    mitcad::build::ListTable table{QStringLiteral("Group%1").arg(t), columns, {}};
    for (int i = 0; i < 50; ++i) {
      const QString keys = t == 1 ? QStringLiteral("Ctrl+Alt+Shift+K%1,N").arg(i) : QStringLiteral("K%1_%2").arg(t).arg(i);
      table.rows.append({keys, QStringLiteral("Does_%1_%2").arg(t).arg(i)});
    }
    tables.append(table);
  }
  return tables;
}

int countOf(const std::vector<PaintedText>& texts, const QString& text) {
  return static_cast<int>(std::count_if(texts.cbegin(), texts.cend(), [&text](const PaintedText& t) { return t.text == text; }));
}

// Shared columns and continued captions: every row once, the columns at
// the same place on every page, the header at the top of each page, a group
// cut by a page break continued under its caption; the default options as
// the BUILD lists have them.
void listPagesTests() {
  using mitcad::build::ListPageOptions;
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QVector<mitcad::build::ListTable> tables = cheatTables();
  {
    RecordingPagedDevice device(folder.filePath(QStringLiteral("unused.pdf")), 100, QSizeF(186.0, 273.0));
    const int pages = mitcad::build::paintListPages(device, QStringLiteral("Title"), QStringLiteral("Subtitle"), tables,
                                                    ListPageOptions{true, true});
    CHECK(pages >= 2);
    CHECK(pages == device.pages());
    const std::vector<PaintedText>& texts = device.texts();
    double doesX = -1.0;
    bool sameX = true;
    std::vector<int> pagesOfGroup(3, 0);
    std::vector<int> firstPageOf(3, 0);
    for (int t = 0; t < 3; ++t) {
      for (int i = 0; i < 50; ++i) {
        const QString does = QStringLiteral("Does_%1_%2").arg(t).arg(i);
        CHECK(countOf(texts, does) == 1);
        CHECK(countOf(texts, tables[t].rows[i][0]) == 1);
        for (const PaintedText& text : texts) {
          if (text.text == does) {
            if (doesX < 0.0) {
              doesX = text.at.x();
            }
            sameX = sameX && near(text.at.x(), doesX, 0.5);
            if (firstPageOf[t] == 0) {
              firstPageOf[t] = text.page;
            }
            pagesOfGroup[t] = std::max(pagesOfGroup[t], text.page);
          }
          if (text.text == tables[t].rows[i][0]) {
            sameX = sameX && near(text.at.x(), 0.0, 0.5);
          }
        }
      }
    }
    CHECK(sameX);
    // The header at the top of each page (on the first under the title).
    CHECK(countOf(texts, QStringLiteral("Keys")) == pages);
    for (int page = 2; page <= pages; ++page) {
      const PaintedText* top = nullptr;
      for (const PaintedText& text : texts) {
        if (text.page == page && (top == nullptr || text.at.y() < top->at.y())) {
          top = &text;
        }
      }
      CHECK(top != nullptr && (top->text == QStringLiteral("Keys") || top->text == QStringLiteral("Does")));
    }
    // A group cut by a page break: its caption with "(continued)" right
    // under the next page's header, above its rows there.
    int cut = -1;
    for (int t = 0; t < 3; ++t) {
      if (pagesOfGroup[t] > firstPageOf[t]) {
        cut = t;
      }
    }
    CHECK(cut >= 0);
    if (cut >= 0) {
      const int next = firstPageOf[cut] + 1;
      const QString caption = QStringLiteral("Group%1 (continued)").arg(cut);
      CHECK(countOf(texts, caption) == 1);
      double captionY = -1.0;
      double headerY = -1.0;
      double rowY = 1e9;
      for (const PaintedText& text : texts) {
        if (text.page != next) {
          continue;
        }
        if (text.text == caption) {
          captionY = text.at.y();
        } else if (text.text == QStringLiteral("Keys")) {
          headerY = text.at.y();
        } else if (text.text.startsWith(QStringLiteral("Does_%1_").arg(cut))) {
          rowY = std::min(rowY, text.at.y());
        }
      }
      CHECK(captionY > headerY && headerY >= 0.0);
      CHECK(captionY < rowY);
    }
    // At most one continued caption a page, none on the first.
    int continued = 0;
    for (const PaintedText& text : texts) {
      if (text.text.contains(QStringLiteral("(continued)"))) {
        ++continued;
        CHECK(text.page > 1);
      }
    }
    CHECK(continued >= 1 && continued <= pages - 1);
  }
  {
    // The default options (the BUILD lists'): a header under each caption,
    // each table's columns its own; a table cut by a page break goes on
    // under its caption with "(continued)" and its own header (mitcad#2116).
    RecordingPagedDevice device(folder.filePath(QStringLiteral("unused-2.pdf")), 100, QSizeF(186.0, 273.0));
    const int pages = mitcad::build::paintListPages(device, QStringLiteral("Cut List"), QStringLiteral("frame, 2026-11-19"),
                                                    tables);
    CHECK(pages >= 2);
    const std::vector<PaintedText>& texts = device.texts();
    for (int t = 0; t < 3; ++t) {
      CHECK(countOf(texts, QStringLiteral("Group%1").arg(t)) == 1);
    }
    // Each page after the first: its top line the continued table's
    // caption, then the header, then that table's rows (or a table that
    // starts there).
    int continued = 0;
    for (int page = 2; page <= pages; ++page) {
      const PaintedText* caption = nullptr;
      double headerY = -1.0;
      double rowY = 1e9;
      double topY = 1e9;
      for (const PaintedText& text : texts) {
        if (text.page != page) {
          continue;
        }
        topY = std::min(topY, text.at.y());
        if (text.text.endsWith(QStringLiteral(" (continued)"))) {
          CHECK(caption == nullptr);
          caption = &text;
        } else if (text.text == QStringLiteral("Keys") && headerY < 0.0) {
          headerY = text.at.y();
        } else if (text.text.startsWith(QStringLiteral("Does_")) && rowY > 1e8) {
          rowY = text.at.y();
        }
      }
      if (caption == nullptr) {
        // A page that starts a table: its caption at the top.
        bool starts = false;
        for (const PaintedText& text : texts) {
          starts = starts || (text.page == page && near(text.at.y(), topY, 0.5) && text.text.startsWith(QStringLiteral("Group")));
        }
        CHECK(starts);
        continue;
      }
      ++continued;
      const QString group = caption->text.left(caption->text.indexOf(QLatin1Char(' ')));
      CHECK(near(caption->at.y(), topY, 0.5));
      CHECK(headerY > caption->at.y() && headerY < rowY);
      // The first row under the header is the continued table's.
      for (const PaintedText& text : texts) {
        if (text.page == page && near(text.at.y(), rowY, 0.5) && text.text.startsWith(QStringLiteral("Does_"))) {
          CHECK(text.text.startsWith(QStringLiteral("Does_%1_").arg(group.mid(5))));
        }
      }
    }
    CHECK(continued >= 1);
    CHECK(countOf(texts, QStringLiteral("Keys")) == 3 + continued);
    // The header right under its caption.
    const PaintedText* caption = nullptr;
    for (const PaintedText& text : texts) {
      if (text.text == QStringLiteral("Group1")) {
        caption = &text;
      }
    }
    const PaintedText* header = nullptr;
    for (const PaintedText& text : texts) {
      if (caption != nullptr && text.text == QStringLiteral("Keys") && text.page == caption->page &&
          text.at.y() > caption->at.y() && (header == nullptr || text.at.y() < header->at.y())) {
        header = &text;
      }
    }
    CHECK(header != nullptr && header->at.y() - caption->at.y() < 40.0);
    // Group1's wider keys move its Does column, unlike shared columns.
    double first = -1.0;
    double second = -1.0;
    for (const PaintedText& text : texts) {
      if (text.text == QStringLiteral("Does_0_0")) {
        first = text.at.x();
      } else if (text.text == QStringLiteral("Does_1_0")) {
        second = text.at.x();
      }
    }
    CHECK(second > first + 1.0);
  }
  // The PDF's paper: A4 and Letter in portrait.
  for (const auto& [paper, width, height] : {std::tuple<QPageSize::PageSizeId, double, double>{QPageSize::A4, 595.0, 842.0},
                                             std::tuple<QPageSize::PageSizeId, double, double>{QPageSize::Letter, 612.0, 792.0}}) {
    const QString path = folder.filePath(QStringLiteral("sheet-%1.pdf").arg(QPageSize::key(paper)));
    QString error;
    int pages = 0;
    const QPageLayout layout(QPageSize(paper), QPageLayout::Portrait, QMarginsF(12, 12, 12, 12), QPageLayout::Millimeter);
    CHECK(mitcad::build::writeListPdf(path, QStringLiteral("Keyboard and Mouse Overview"), QStringLiteral("Mouse: MitCad"),
                                      tables, error, layout, ListPageOptions{true, true}, &pages));
    const PdfPages written = pdfPages(path);
    CHECK(pages >= 2 && written.count == pages);
    CHECK(!written.boxes.empty());
    for (const QSizeF& box : written.boxes) {
      CHECK(near(box.width(), width, 1.0) && near(box.height(), height, 1.0));
    }
  }
  // The cheat sheet's paper: File › Print's when A4 or Letter, else by the
  // measurement system.
  CHECK(listPaper(paperSetting(QPageSize::Letter), QLocale::MetricSystem) == QPageSize::Letter);
  CHECK(listPaper(QString(), QLocale::MetricSystem) == QPageSize::A4);
  CHECK(listPaper(QString(), QLocale::ImperialUSSystem) == QPageSize::Letter);
  CHECK(listPaper(paperSetting(QPageSize::A3), QLocale::MetricSystem) == QPageSize::A4);
  CHECK(listPaper(paperSetting(QPageSize::A4), QLocale::ImperialUSSystem) == QPageSize::A4);
}

// The same pages at every resolution (mitcad#2096: the PDF at 300 dpi and
// the print broke one row apart), and the space under the header's rule.
void listPageBreakTests() {
  using mitcad::build::ListPageOptions;
  QTemporaryDir folder;
  CHECK(folder.isValid());
  QVector<mitcad::build::ListTable> tables = cheatTables();
  // Rows of their own count, so that a break lands at every place of a page.
  tables[2].rows.resize(37);
  // 254 mm: whole pixels at every resolution here, as a printer's page.
  const QSizeF paper(186.0, 254.0);
  std::vector<std::vector<int>> pagesOf;
  for (const int dpi : {100, 300, 600, 1200}) {
    RecordingPagedDevice device(folder.filePath(QStringLiteral("unused-%1.pdf").arg(dpi)), dpi, paper);
    const int pages = mitcad::build::paintListPages(device, QStringLiteral("Title"), QStringLiteral("Subtitle"), tables,
                                                    ListPageOptions{true, true});
    CHECK(pages >= 2);
    std::vector<int> rowPages;
    for (int t = 0; t < tables.size(); ++t) {
      for (const QStringList& row : tables[t].rows) {
        int page = 0;
        for (const PaintedText& text : device.texts()) {
          if (text.text == row[1]) {
            page = text.page;
          }
        }
        rowPages.push_back(page);
      }
    }
    pagesOf.push_back(rowPages);
    // The first caption one header line and the conventions' 4 pt under the
    // header: the rule between them does not touch it.
    double headerY = -1.0;
    double captionY = -1.0;
    for (const PaintedText& text : device.texts()) {
      if (text.page == 1 && text.text == QStringLiteral("Keys")) {
        headerY = text.at.y();
      } else if (text.page == 1 && text.text == QStringLiteral("Group0")) {
        captionY = text.at.y();
      }
    }
    QFont bold(QStringLiteral("Helvetica"));
    bold.setPointSizeF(8.5);
    bold.setBold(true);
    QImage reference(1, 1, QImage::Format_Mono);
    reference.setDotsPerMeterX(qRound(1200 / 0.0254));
    reference.setDotsPerMeterY(qRound(1200 / 0.0254));
    const double line = QFontMetricsF(bold, &reference).height() * 72.0 / 1200.0;
    CHECK(headerY >= 0.0 && captionY > headerY);
    CHECK(near((captionY - headerY) * 72.0 / dpi, line + 4.0, 1.5 * 72.0 / dpi));
  }
  for (std::size_t d = 1; d < pagesOf.size(); ++d) {
    CHECK(pagesOf[d] == pagesOf[0]);
  }
}

// A long name of `repeats` parts.
QString longName(int i, int repeats) {
  return QStringLiteral("Component %1 ").arg(i) + QString(QStringLiteral("with a very long name ")).repeated(repeats).trimmed();
}

// Whether `text` was cut: it ends in the ellipsis Qt's elidedText puts
// there, or in three dots when the font has no ellipsis (on Windows the
// offscreen platform's font database holds only the app's ISO lettering
// font, which has none: mitcad#2158).
bool cutText(const QString& text) {
  return text.endsWith(QChar(0x2026)) || text.endsWith(QStringLiteral("..."));
}

// Whether `name` is painted whole on two lines: a text that starts it and,
// at the same x a line lower, the rest.
bool paintedOnTwoLines(const std::vector<PaintedText>& texts, const QString& name) {
  for (const PaintedText& first : texts) {
    if (first.text.isEmpty() || !name.startsWith(first.text) || first.text == name) {
      continue;
    }
    for (const PaintedText& second : texts) {
      if (second.page == first.page && near(second.at.x(), first.at.x(), 0.5) && second.at.y() > first.at.y() &&
          first.text + QLatin1Char(' ') + second.text == name) {
        return true;
      }
    }
  }
  return false;
}

// The same columns and cells at every resolution (mitcad#2116: the PDF at
// 300 dpi made its font 8.4 pt and a 1200 dpi printer 8.52 pt, so their
// columns and cut cells differed): each text at the same place in points,
// the rows on the same pages, the header repeated on each continuation
// page. The name keeps its room on paper too (docs/ui-conventions.md,
// "Columns: the name keeps its room"): a name too long for the line wraps
// whole onto a second line while the other columns can give room, and only
// a name longer than two lines is cut, at the end of its second line; the
// other columns and the headers stay whole.
void listPageColumnsTests() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  QVector<mitcad::build::ListTable> tables;
  const QStringList columns{QStringLiteral("Quantity"), QStringLiteral("Component"), QStringLiteral("Supplier")};
  mitcad::build::ListTable stock{QStringLiteral("Stock"), columns, {}};
  stock.nameColumn = 1;
  for (int i = 0; i < 70; ++i) {
    const QString name = i == 27 ? longName(i, 30) : i % 9 == 0 ? longName(i, 8) : QStringLiteral("Component %1").arg(i);
    stock.rows.append({QString::number(i % 4 + 1), name, QStringLiteral("Supplier %1").arg(i)});
  }
  tables.append(stock);
  tables.append({QStringLiteral("Other Components"), {QStringLiteral("Quantity"), QStringLiteral("Part")},
                 {{QStringLiteral("1"), QStringLiteral("Bracket")}, {QStringLiteral("2"), QStringLiteral("Plate")}}});
  // 254 x 177.8 mm: whole pixels at every resolution here, as a printer's
  // page.
  const QSizeF paper(254.0, 177.8);
  struct Seen {
    int page;
    double x;
    double y;
  };
  std::vector<std::vector<std::pair<QString, Seen>>> runs;
  for (const int dpi : {100, 300, 600, 1200}) {
    RecordingPagedDevice device(folder.filePath(QStringLiteral("columns-%1.pdf").arg(dpi)), dpi, paper);
    const int pages = mitcad::build::paintListPages(device, QStringLiteral("Cut List"), QStringLiteral("frame"), tables);
    CHECK(pages >= 2);
    std::vector<std::pair<QString, Seen>> run;
    for (const PaintedText& text : device.texts()) {
      run.push_back({text.text, {text.page, text.at.x() * 72.0 / dpi, text.at.y() * 72.0 / dpi}});
    }
    // The long names whole on two lines; only the name longer than two
    // lines cut, on its second; the other columns and the headers whole.
    for (int i = 0; i < 70; i += 9) {
      CHECK(i == 27 || paintedOnTwoLines(device.texts(), longName(i, 8)));
    }
    int cut = 0;
    for (const PaintedText& text : device.texts()) {
      if (cutText(text.text)) {
        ++cut;
        // On the second line, under the first.
        CHECK(!text.text.startsWith(QStringLiteral("Component")));
      }
    }
    CHECK(cut == 1);
    bool firstLine = false;
    for (const PaintedText& text : device.texts()) {
      firstLine = firstLine || (text.text.startsWith(QStringLiteral("Component 27 with")) && longName(27, 30).startsWith(text.text));
    }
    CHECK(firstLine);
    for (int i = 0; i < 70; ++i) {
      CHECK(countOf(device.texts(), QStringLiteral("Supplier %1").arg(i)) == 1);
    }
    CHECK(countOf(device.texts(), QStringLiteral("Quantity")) >= pages);
    // The Stock header on every page that has its rows.
    for (int page = 1; page <= pages; ++page) {
      bool rows = false;
      bool header = false;
      for (const PaintedText& text : device.texts()) {
        rows = rows || (text.page == page && text.text.startsWith(QStringLiteral("Supplier ")));
        header = header || (text.page == page && text.text == QStringLiteral("Supplier"));
      }
      CHECK(!rows || header);
    }
    runs.push_back(run);
  }
  for (std::size_t d = 1; d < runs.size(); ++d) {
    CHECK(runs[d].size() == runs[0].size());
    for (std::size_t i = 0; i < runs[d].size() && i < runs[0].size(); ++i) {
      CHECK(runs[d][i].first == runs[0][i].first);
      CHECK(runs[d][i].second.page == runs[0][i].second.page);
      // Within one device pixel at 100 dpi.
      CHECK(near(runs[d][i].second.x, runs[0][i].second.x, 0.75));
      CHECK(near(runs[d][i].second.y, runs[0][i].second.y, 0.75));
    }
  }
  // Other columns too wide to fit beside the name: the name keeps a third
  // of the page, the others are cut.
  {
    QStringList wide{QStringLiteral("Quantity"), QStringLiteral("Component")};
    QStringList cells{QStringLiteral("1"), longName(0, 3)};
    for (int c = 0; c < 6; ++c) {
      wide.append(QStringLiteral("Column %1").arg(c));
      cells.append(QStringLiteral("A long note of column %1 that takes much of the page").arg(c));
    }
    // A name with spaces at its end: no empty second line.
    mitcad::build::ListTable table{QStringLiteral("Wide"), wide, {cells, {QStringLiteral("2"), QStringLiteral("Short   "), QStringLiteral("x")}}};
    table.nameColumn = 1;
    RecordingPagedDevice device(folder.filePath(QStringLiteral("wide.pdf")), 300, paper);
    CHECK(mitcad::build::paintListPages(device, QStringLiteral("Cut List"), QStringLiteral("frame"), {table}) == 1);
    double componentX = -1.0;
    double nextX = -1.0;
    for (const PaintedText& text : device.texts()) {
      if (text.text == QStringLiteral("Component")) {
        componentX = text.at.x();
      } else if (text.text == QStringLiteral("Column 0")) {
        nextX = text.at.x();
      }
    }
    // A third of the paint rectangle's width: the recording device's whole
    // page, in its pixels.
    CHECK(componentX >= 0.0 && nextX - componentX >= device.width() / 3.0 - 1.0);
    CHECK(paintedOnTwoLines(device.texts(), longName(0, 3)));
    int cut = 0;
    for (const PaintedText& text : device.texts()) {
      cut += text.text.startsWith(QStringLiteral("A long note")) && cutText(text.text) ? 1 : 0;
    }
    CHECK(cut == 6);
    for (const PaintedText& text : device.texts()) {
      CHECK(!text.text.trimmed().isEmpty());
    }
  }
}

// The stock table with timber (mitcad#7302) on the lists' own page: its
// headings are too wide for one line beside the name, so they go on two,
// whole, as the window's table has them; nothing is cut, and the rows start
// under the second line. With room for one line they keep it.
void listPageHeadingsTests() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QStringList headings{QStringLiteral("Component"),
                             QStringLiteral("Maximum Stock Length (mm)"),
                             QStringLiteral("Pieces (mm, in cutting order; | between stock pieces)"),
                             QStringLiteral("Stock Pieces"),
                             QStringLiteral("Offcut (mm)"),
                             QStringLiteral("Too Long for the Stock (mm)"),
                             QStringLiteral("Size"),
                             QStringLiteral("Stock Lengths Used (mm)")};
  const QString name = QStringLiteral("Dimensioned timber 48x98");
  mitcad::build::ListTable stock{QStringLiteral("Stock"),
                                 headings,
                                 {{name, QStringLiteral("5400.0"), QStringLiteral("1200.0"), QStringLiteral("1"),
                                   QStringLiteral("1494.0"), QString(), QString(), QStringLiteral("2700.0")}}};
  stock.nameColumn = 0;
  // The columns' texts on one line each, in mm, as paintListPages measures
  // them. The pages follow from it, not from a paper: with a narrower font
  // (Windows' offscreen platform has another) the headings fit A4 in
  // landscape on one line (mitcad#7619).
  QImage reference(1, 1, QImage::Format_Mono);
  reference.setDotsPerMeterX(qRound(1200 / 0.0254));
  reference.setDotsPerMeterY(qRound(1200 / 0.0254));
  QFont font(QStringLiteral("Helvetica"));
  font.setPixelSize(qRound(8.5 * 1200.0 / 72.0));
  double oneLineWidth = QFontMetricsF(font, &reference).horizontalAdvance(name);
  font.setBold(true);
  for (const QString& heading : headings.mid(1)) {
    oneLineWidth += QFontMetricsF(font, &reference).horizontalAdvance(heading);
  }
  oneLineWidth *= 25.4 / 1200.0;
  // Too narrow for that, with room for the headings on two lines; and wide.
  for (const bool narrow : {true, false}) {
    RecordingPagedDevice device(folder.filePath(QStringLiteral("headings.pdf")), 300,
                                QSizeF((narrow ? 0.85 : 1.5) * oneLineWidth, 186.0));
    CHECK(mitcad::build::paintListPages(device, QStringLiteral("Cut List"), QStringLiteral("frame"), {stock}) == 1);
    double lowest = -1.0;
    double rowY = -1.0;
    for (const QString& heading : headings) {
      const bool oneLine = countOf(device.texts(), heading) == 1;
      CHECK(oneLine || (narrow && paintedOnTwoLines(device.texts(), heading)));
    }
    CHECK((countOf(device.texts(), headings[2]) == 1) == !narrow);
    for (const PaintedText& text : device.texts()) {
      CHECK(!cutText(text.text));
      if (text.text == name) {
        rowY = text.at.y();
      } else if (text.text.endsWith(QStringLiteral("(mm)")) || text.text.endsWith(QStringLiteral("stock pieces)"))) {
        lowest = std::max(lowest, text.at.y());
      }
    }
    CHECK(lowest >= 0.0 && rowY > lowest);
    CHECK(countOf(device.texts(), QStringLiteral("1494.0")) == 1);
    CHECK(countOf(device.texts(), QStringLiteral("2700.0")) == 1);
  }
}

// A sheet as the model writes it: millimetres in its view box.
bool writeSheet(const QString& path, double width, double height) {
  QFile file(path);
  if (!file.open(QIODevice::WriteOnly)) {
    return false;
  }
  const QString svg =
      QStringLiteral("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
                     "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"%1mm\" height=\"%2mm\" viewBox=\"0 0 %1 %2\">\n"
                     "<rect x=\"0\" y=\"0\" width=\"%1\" height=\"%2\" fill=\"white\"/>\n"
                     "<line x1=\"10\" y1=\"10\" x2=\"%3\" y2=\"10\" fill=\"none\" stroke=\"black\" stroke-width=\"0.35\"/>\n"
                     "</svg>\n")
          .arg(width)
          .arg(height)
          .arg(width - 10.0);
  return file.write(svg.toUtf8()) > 0;
}

void drawingPdfTests() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QString first = folder.filePath(QStringLiteral("sheet.svg"));
  const QString second = folder.filePath(QStringLiteral("sheet-2.svg"));
  CHECK(writeSheet(first, 297.0, 210.0));
  CHECK(writeSheet(second, 420.0, 297.0));
  QString error;
  QVector<PrintPicture> sheets{svgPicture(first, &error), svgPicture(second, &error)};
  CHECK(sheets[0].valid() && sheets[1].valid());
  CHECK(sheets[0].size == QSizeF(297.0, 210.0) && sheets[1].size == QSizeF(420.0, 297.0));
  CHECK(!svgPicture(folder.filePath(QStringLiteral("missing.svg")), &error).valid() && !error.isEmpty());
  // The A3 sheet takes an A3 page in landscape.
  const QPageLayout a3 = sheetLayout(QSizeF(420.0, 297.0));
  CHECK(a3.orientation() == QPageLayout::Landscape && a3.pageSize().id() == QPageSize::A3);
  const QString both = folder.filePath(QStringLiteral("drawing.pdf"));
  {
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    printer.setOutputFileName(both);
    printer.setFullPage(true);
    printer.setPageLayout(sheetLayout(sheets[0].size));
    int fitted = -1;
    CHECK(printSheets(printer, sheets, error, &fitted) == 2);
    CHECK(fitted == 0);
  }
  const PdfPages pages = pdfPages(both);
  CHECK(pages.count == 2);
  CHECK(boxIs(pages, 0, 297.0, 210.0));
  CHECK(boxIs(pages, 1, 420.0, 297.0));
  // The page range picks the sheets: the second alone.
  const QString range = folder.filePath(QStringLiteral("second.pdf"));
  {
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    printer.setOutputFileName(range);
    printer.setPrintRange(QPrinter::PageRange);
    QPageRanges ranges;
    ranges.addPage(2);
    printer.setPageRanges(ranges);
    CHECK(!pageWanted(printer, 1) && pageWanted(printer, 2));
    CHECK(printSheets(printer, sheets, error) == 1);
  }
  const PdfPages one = pdfPages(range);
  CHECK(one.count == 1);
  CHECK(boxIs(one, 0, 420.0, 297.0));
}

// A line or a path painted: where (the device's pixels) and with what pen
// (its width in pixels, its dashes in its widths).
struct StrokedItem {
  QLineF line;     // a line's ends; empty for a path
  QRectF bounds;   // a path's bounds; empty for a line
  QPen pen;
  double scale = 1.0; // device pixels per unit of the pen
};

class PenRecordingEngine : public QPaintEngine {
public:
  PenRecordingEngine() : QPaintEngine(QPaintEngine::AllFeatures) {}
  bool begin(QPaintDevice*) override { return true; }
  bool end() override { return true; }
  void updateState(const QPaintEngineState& changed) override {
    if (changed.state() & QPaintEngine::DirtyTransform) {
      m_transform = changed.transform();
    }
    if (changed.state() & QPaintEngine::DirtyPen) {
      m_pen = changed.pen();
    }
  }
  using QPaintEngine::drawLines;
  void drawLines(const QLineF* lines, int count) override {
    for (int i = 0; i < count; ++i) {
      stroked.push_back({m_transform.map(lines[i]), QRectF(), m_pen, scaleOf()});
    }
  }
  using QPaintEngine::drawPolygon;
  void drawPolygon(const QPointF*, int, PolygonDrawMode) override {}
  void drawPath(const QPainterPath& path) override {
    stroked.push_back({QLineF(), m_transform.map(path).boundingRect(), m_pen, scaleOf()});
  }
  void drawPixmap(const QRectF&, const QPixmap&, const QRectF&) override {}
  Type type() const override { return QPaintEngine::User; }

  std::vector<StrokedItem> stroked;

private:
  double scaleOf() const { return std::sqrt(std::abs(m_transform.determinant())); }
  QTransform m_transform;
  QPen m_pen;
};

class PenRecordingDevice : public QPaintDevice {
public:
  PenRecordingDevice(int dpi, const QSizeF& mm) : m_dpi(dpi), m_mm(mm) {}
  QPaintEngine* paintEngine() const override { return &m_engine; }
  const std::vector<StrokedItem>& stroked() const { return m_engine.stroked; }

protected:
  int metric(PaintDeviceMetric which) const override {
    switch (which) {
    case PdmWidth:
      return static_cast<int>(std::ceil(m_mm.width() * m_dpi / 25.4));
    case PdmHeight:
      return static_cast<int>(std::ceil(m_mm.height() * m_dpi / 25.4));
    case PdmWidthMM:
      return static_cast<int>(std::ceil(m_mm.width()));
    case PdmHeightMM:
      return static_cast<int>(std::ceil(m_mm.height()));
    case PdmDpiX:
    case PdmDpiY:
    case PdmPhysicalDpiX:
    case PdmPhysicalDpiY:
      return m_dpi;
    case PdmDepth:
      return 32;
    case PdmNumColors:
      return INT_MAX;
    case PdmDevicePixelRatio:
      return 1;
    case PdmDevicePixelRatioScaled:
      return static_cast<int>(QPaintDevice::devicePixelRatioFScale());
    default:
      return QPaintDevice::metric(which);
    }
  }

private:
  int m_dpi;
  QSizeF m_mm;
  mutable PenRecordingEngine m_engine;
};

// File › Print of a drawing's hidden edges (mitcad#2477, GitHub #695): the
// sheet's SVG as the model writes it (core/model-drawing/src/svg.rs: a
// hidden line 40 mm long, a hidden circle of radius 5 as its two halves
// from its top, a visible line), printed as printSheets paints it. The
// print engine gets each hidden edge where the sheet has it with the pen
// table's pen (0.18 mm, 3 mm dashes 1 mm apart, round caps), the visible
// line continuous; painted on pixels at 600 dpi the hidden line shows its
// 10 dashes, each at its place on the sheet.
void drawingHiddenEdgePrintTests() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QString path = folder.filePath(QStringLiteral("sheet.svg"));
  {
    QFile file(path);
    CHECK(file.open(QIODevice::WriteOnly));
    const char* svg =
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200mm\" height=\"100mm\" viewBox=\"0 0 200 100\">\n"
        "<rect x=\"0\" y=\"0\" width=\"200\" height=\"100\" fill=\"white\"/>\n"
        "<g class=\"view\" id=\"view-1\">\n"
        "<line x1=\"10\" y1=\"80\" x2=\"50\" y2=\"80\" fill=\"none\" stroke=\"black\" stroke-width=\"0.18\" "
        "stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-dasharray=\"3 1\"/>\n"
        "<path d=\"M 100 45 A 5 5 0 0 0 100 55 A 5 5 0 0 0 100 45\" fill=\"none\" stroke=\"black\" "
        "stroke-width=\"0.18\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-dasharray=\"3 1\"/>\n"
        "<line x1=\"10\" y1=\"20\" x2=\"190\" y2=\"20\" fill=\"none\" stroke=\"black\" stroke-width=\"0.35\" "
        "stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n"
        "</g>\n"
        "</svg>\n";
    CHECK(file.write(svg) > 0);
  }
  QString error;
  const PrintPicture sheet = svgPicture(path, &error);
  CHECK(sheet.valid());
  if (!sheet.valid()) {
    return;
  }
  constexpr int kDpi = 600;
  constexpr double pixelsPerMm = kDpi / 25.4;
  // As printSheets paints a sheet on paper of its size.
  const auto paintSheet = [&sheet](QPainter& painter) {
    painter.scale(pixelsPerMm, pixelsPerMm);
    painter.setClipRect(QRectF(QPointF(0.0, 0.0), sheet.size));
    sheet.paint(painter, 1.0);
  };
  PenRecordingDevice device(kDpi, sheet.size);
  {
    QPainter painter(&device);
    paintSheet(painter);
  }
  const auto hiddenPen = [](const StrokedItem& item) {
    const QPen& pen = item.pen;
    const QVector<qreal> dashes = pen.dashPattern();
    return pen.style() == Qt::CustomDashLine && dashes.size() == 2 && near(pen.widthF(), 0.18, 1e-9) &&
           near(dashes[0] * pen.widthF(), 3.0, 1e-9) && near(dashes[1] * pen.widthF(), 1.0, 1e-9) &&
           near(pen.dashOffset(), 0.0, 1e-12) && pen.capStyle() == Qt::RoundCap &&
           near(item.scale, pixelsPerMm, 1e-6);
  };
  int hiddenLines = 0;
  int hiddenCircles = 0;
  int visible = 0;
  for (const StrokedItem& item : device.stroked()) {
    if (!item.line.isNull()) {
      if (near(item.line.p1().y(), 80.0 * pixelsPerMm, 0.5)) {
        ++hiddenLines;
        CHECK(hiddenPen(item));
        CHECK(near(item.line.p1().x(), 10.0 * pixelsPerMm, 0.5) && near(item.line.p2().x(), 50.0 * pixelsPerMm, 0.5));
      } else if (near(item.line.p1().y(), 20.0 * pixelsPerMm, 0.5)) {
        ++visible;
        CHECK(item.pen.style() == Qt::SolidLine && near(item.pen.widthF(), 0.35, 1e-9));
      }
    } else if (item.pen.style() != Qt::NoPen && item.bounds.width() < 20.0 * pixelsPerMm &&
               near(item.bounds.center().x(), 100.0 * pixelsPerMm, 1.0) &&
               near(item.bounds.center().y(), 50.0 * pixelsPerMm, 1.0)) {
      ++hiddenCircles;
      CHECK(hiddenPen(item));
      CHECK(near(item.bounds.width(), 10.0 * pixelsPerMm, 1.0) && near(item.bounds.height(), 10.0 * pixelsPerMm, 1.0));
    }
  }
  CHECK(hiddenLines == 1);
  CHECK(hiddenCircles == 1);
  CHECK(visible == 1);

  // On pixels: the band of the sheet from y 75 to 85 mm, 60 mm wide; the
  // hidden line's row (y 80 mm) between x 5 and 55 mm.
  QImage image(static_cast<int>(std::ceil(60.0 * pixelsPerMm)), static_cast<int>(std::ceil(10.0 * pixelsPerMm)),
               QImage::Format_RGB32);
  image.fill(Qt::white);
  {
    QPainter painter(&image);
    painter.translate(0.0, -75.0 * pixelsPerMm);
    paintSheet(painter);
  }
  const int row = static_cast<int>(std::floor(5.0 * pixelsPerMm));
  std::vector<std::pair<int, int>> runs;
  int start = -1;
  for (int x = static_cast<int>(5.0 * pixelsPerMm); x < static_cast<int>(55.0 * pixelsPerMm); ++x) {
    const bool ink = qGray(image.pixel(x, row)) < 128;
    if (ink && start < 0) {
      start = x;
    } else if (!ink && start >= 0) {
      runs.emplace_back(start, x - 1);
      start = -1;
    }
  }
  CHECK(runs.size() == 10);
  for (std::size_t i = 0; i < std::min<std::size_t>(runs.size(), 10); ++i) {
    // Each dash 3 mm and its caps (3.18 mm) about 11.5 + 4i mm.
    const double middle = (runs[i].first + runs[i].second + 1) / 2.0 / pixelsPerMm;
    const double length = (runs[i].second - runs[i].first + 1) / pixelsPerMm;
    CHECK(near(middle, 11.5 + 4.0 * static_cast<double>(i), 0.1));
    CHECK(near(length, 3.18, 0.15));
  }
}

// mitcad#1591: finding the printer waited on the print system with the
// window frozen (a network printer that does not answer: a minute). The
// work runs on another thread while the application's timers still fire,
// and waitForWork returns when it is done.
void waitForWorkTests() {
  std::atomic<bool> fired{false};
  QTimer::singleShot(0, [&fired] { fired = true; });
  std::atomic<bool> otherThread{false};
  std::atomic<bool> firedMeanwhile{false};
  std::atomic<bool> done{false};
  QThread* const uiThread = QThread::currentThread();
  waitForWork(nullptr, QStringLiteral("Print"), QStringLiteral("Looking for printers…"),
              [&fired, &otherThread, &firedMeanwhile, &done, uiThread] {
                otherThread = QThread::currentThread() != uiThread;
                // The timer fires while this waits (at most 10 s).
                QElapsedTimer waited;
                waited.start();
                while (!fired && waited.elapsed() < 10000) {
                  QThread::msleep(5);
                }
                firedMeanwhile = fired.load();
                done = true;
              },
              100);
  CHECK(otherThread);
  CHECK(firedMeanwhile);
  CHECK(done);
  // The printer itself: here a PDF one (no print server in the test,
  // app/CMakeLists.txt), found the same way.
  const std::unique_ptr<QPrinter> printer = newPrinter(nullptr);
  CHECK(printer != nullptr);
}

// A drawing's sheets on a printer's paper (mitcad#4582, GitHub #1599: a
// 1:1 landscape ANSI A sheet came out at 3.875 in for 5 in, the scale of
// fitting it to portrait Letter). A sheet keeps its size on paper of its
// size in either orientation (turned a quarter on the other one), and on a
// larger paper; only a smaller paper scales it, and scaledSheets names
// those pages with their scale for the question before printing.
void sheetPlacementTests() {
  const QSizeF ansiA(279.4, 215.9);       // landscape
  const QSizeF letter(215.9, 279.4);      // portrait paper
  const QSizeF a3(420.0, 297.0);          // landscape
  const QSizeF a4(210.0, 297.0);          // portrait
  const QSizeF cutSheet(190.0, 190.0);
  const auto mappedBounds = [](const SheetPlacement& placement, const QSizeF& sheet) {
    return placement.toPaper.mapRect(QRectF(QPointF(0.0, 0.0), sheet));
  };
  const auto sameRect = [](const QRectF& a, const QRectF& b) {
    return near(a.left(), b.left(), 1e-9) && near(a.top(), b.top(), 1e-9) && near(a.width(), b.width(), 1e-9) &&
           near(a.height(), b.height(), 1e-9);
  };
  // The paper of the sheet's size and orientation: as it is.
  {
    const SheetPlacement placed = placeSheet(ansiA, ansiA);
    CHECK(!placed.turned && !placed.scaled() && placed.toPaper.isIdentity());
  }
  // The reported case: the same paper in portrait, as a driver that keeps
  // its own orientation leaves it. Turned, at its size: the 5 in span
  // (127 mm) across the sheet is 127 mm down the paper, the sheet's top
  // along the paper's left edge.
  {
    const SheetPlacement placed = placeSheet(ansiA, letter);
    CHECK(placed.turned && !placed.scaled() && near(placed.scale, 1.0, 1e-12));
    CHECK(sameRect(mappedBounds(placed, ansiA), QRectF(QPointF(0.0, 0.0), letter)));
    const QLineF span = placed.toPaper.map(QLineF(76.2, 100.0, 203.2, 100.0));
    CHECK(near(span.length(), 127.0, 1e-9) && near(span.dx(), 0.0, 1e-9));
    CHECK(near(placed.toPaper.map(QPointF(0.0, 0.0)).x(), 0.0, 1e-9));
    CHECK(near(placed.toPaper.map(QPointF(0.0, 0.0)).y(), letter.height(), 1e-9));
    CHECK(near(placed.toPaper.map(QPointF(ansiA.width(), 0.0)).y(), 0.0, 1e-9));
  }
  // Within 0.5 mm of the paper's size: its paper, not scaled.
  CHECK(!placeSheet(QSizeF(297.3, 210.0), QSizeF(297.0, 210.0)).scaled());
  CHECK(!placeSheet(QSizeF(297.3, 210.0), QSizeF(210.0, 297.0)).scaled());
  // A larger paper keeps the scale, centred, unturned when it fits both
  // ways; a sheet that fits only turned is turned.
  {
    const SheetPlacement placed = placeSheet(a4, QSizeF(297.0, 420.0));
    CHECK(!placed.turned && !placed.scaled());
    CHECK(sameRect(mappedBounds(placed, a4), QRectF(43.5, 61.5, 210.0, 297.0)));
    const SheetPlacement cut = placeSheet(cutSheet, letter);
    CHECK(!cut.turned && !cut.scaled());
    const SheetPlacement wide = placeSheet(QSizeF(250.0, 100.0), letter);
    CHECK(wide.turned && !wide.scaled());
    CHECK(sameRect(mappedBounds(wide, QSizeF(250.0, 100.0)), QRectF(57.95, 14.7, 100.0, 250.0)));
  }
  // A smaller paper: scaled down, turned when that shows it larger, centred.
  {
    const SheetPlacement placed = placeSheet(a3, a4);
    CHECK(placed.turned && placed.scaled() && near(placed.scale, 210.0 / 297.0, 1e-12));
    const QRectF bounds = mappedBounds(placed, a3);
    CHECK(near(bounds.center().x(), 105.0, 1e-9) && near(bounds.center().y(), 148.5, 1e-9));
    CHECK(near(bounds.width(), 210.0, 1e-9) && bounds.height() <= 297.0 + 1e-9);
    const SheetPlacement upright = placeSheet(QSizeF(300.0, 400.0), a4);
    CHECK(!upright.turned && near(upright.scale, 0.7, 1e-12));
  }

  // A mixed-size drawing book on one portrait Letter paper: the A3 sheet
  // alone prints scaled; on pages of their own sizes (a PDF file) none.
  const QVector<QSizeF> book{ansiA, letter, a3, cutSheet};
  {
    const std::vector<ScaledSheet> scaled = scaledSheets(book, {1, 2, 3, 4}, &letter);
    CHECK(scaled.size() == 1);
    if (scaled.size() == 1) {
      CHECK(scaled[0].page == 3 && near(scaled[0].scale, 279.4 / 420.0, 1e-12));
    }
    CHECK(scaledSheets(book, {1, 2, 4}, &letter).empty());
    CHECK(scaledSheets(book, {1, 2, 3, 4}, nullptr).empty());
    // On portrait A4 the Letter sheets do not fit either.
    const std::vector<ScaledSheet> onA4 = scaledSheets(book, {1, 2, 3, 4}, &a4);
    CHECK(onA4.size() == 3);
    if (onA4.size() == 3) {
      CHECK(onA4[0].page == 1 && onA4[1].page == 2 && onA4[2].page == 3);
      CHECK(near(onA4[0].scale, 210.0 / 215.9, 1e-12));
    }
  }
  // A PDF printer: each sheet on a page of its size.
  {
    QVector<PrintPicture> sheets;
    for (const QSizeF& size : book) {
      PrintPicture sheet;
      sheet.size = size;
      sheet.paint = [](QPainter&, double) {};
      sheets << sheet;
    }
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    CHECK(scaledSheets(printer, sheets).empty());
  }
  // A sheet's page of its size: a size just off a standard paper's is its
  // own, so that it is not scaled on it.
  {
    const QPageLayout own = sheetLayout(QSizeF(297.8, 210.0));
    CHECK(!placeSheet(QSizeF(297.8, 210.0), own.fullRect(QPageLayout::Millimeter).size()).scaled());
    CHECK(sheetLayout(QSizeF(297.0, 210.0)).pageSize().id() == QPageSize::A4);
  }

  // The question's texts, in a locale of its own.
  const QLocale saved;
  QLocale::setDefault(QLocale::c());
  CHECK(scalePercent(0.772727) == QStringLiteral("77.3%"));
  CHECK(scalePercent(1.0) == QStringLiteral("100%"));
  CHECK(scalePercent(1.41421) == QStringLiteral("141.4%"));
  CHECK(scalePercent(0.5) == QStringLiteral("50%"));
  {
    const ScaledSheetsText one = scaledSheetsText({{1, 0.772727}}, 1);
    CHECK(one.text.contains(QStringLiteral("77.3%")) && one.details.isEmpty());
    CHECK(scaledSheetsText({}, 3).text.isEmpty());
    const ScaledSheetsText some = scaledSheetsText({{3, 279.4 / 420.0}}, 4);
    CHECK(!some.text.isEmpty() && some.details == QStringLiteral("Page 3 at 66.5% of its size"));
    std::vector<ScaledSheet> many;
    for (int page = 1; page <= 14; ++page) {
      many.push_back({page, 0.5});
    }
    const QStringList lines = scaledSheetsText(many, 14).details.split(QLatin1Char('\n'));
    CHECK(lines.size() == 13);
    if (lines.size() == 13) {
      CHECK(lines.front() == QStringLiteral("Page 1 at 50% of its size"));
      CHECK(lines.back().contains(QStringLiteral("2")));
    }
  }
  QLocale::setDefault(saved);

  // Painted as printSheets paints it: the 5 in line of the landscape sheet
  // on the portrait paper is 5 in long on the device, upright.
  PrintPicture sheet;
  sheet.size = ansiA;
  sheet.paint = [](QPainter& painter, double scale) {
    painter.setPen(QPen(Qt::black, 0.35 / scale));
    painter.drawLine(QLineF(76.2, 100.0, 203.2, 100.0));
  };
  constexpr int kDpi = 600;
  constexpr double pixelsPerMm = kDpi / 25.4;
  PenRecordingDevice device(kDpi, letter);
  {
    QPainter painter(&device);
    paintSheet(painter, pixelsPerMm, sheet, placeSheet(sheet.size, letter));
  }
  int lines = 0;
  for (const StrokedItem& item : device.stroked()) {
    if (!item.line.isNull()) {
      ++lines;
      CHECK(near(item.line.length(), 127.0 * pixelsPerMm, 0.5));
      CHECK(near(item.line.dx(), 0.0, 0.5));
      CHECK(near(item.line.p1().x(), 100.0 * pixelsPerMm, 0.5));
    }
  }
  CHECK(lines == 1);
}

} // namespace

// A Tangent between two curves prints a symbol beside each of them, as
// sketch mode shows it (mitcad#5894, GitHub mitcad/Mitcad#1839): a slot's
// end arc c3 tangent to a vertical construction line c4 (k6) and to a
// bottom line c5 (k7) prints two Tangent symbols beside the arc and one
// beside each line, in either order of creation; a Tangent at a point
// stays beside its point, and Equal keeps its shared symbol.
void tangentPairPrintTests() {
  const auto build = [](bool verticalFirst) {
    sk::SketchModel model;
    for (const char* id : {"p1", "p2"}) {
      sk::PointData p;
      p.id = QString::fromLatin1(id);
      model.points.push_back(p);
    }
    for (const char* id : {"c3", "c4", "c5"}) {
      sk::CurveData c;
      c.id = QString::fromLatin1(id);
      c.type = QString::fromLatin1(std::strcmp(id, "c3") == 0 ? "arc" : "line");
      model.curves.push_back(c);
    }
    const auto constraint = [](const char* id, const char* type, const QStringList& refs) {
      sk::ConstraintData k;
      k.id = QString::fromLatin1(id);
      k.type = QString::fromLatin1(type);
      k.refs = refs;
      return k;
    };
    const QString first = QString::fromLatin1(verticalFirst ? "c4" : "c5");
    const QString second = QString::fromLatin1(verticalFirst ? "c5" : "c4");
    model.constraints.push_back(constraint("k6", "tangent", {QStringLiteral("c3"), first}));
    model.constraints.push_back(constraint("k7", "tangent", {second, QStringLiteral("c3")}));
    sk::ConstraintData atPoint = constraint("k8", "tangent", {QStringLiteral("c3"), QStringLiteral("c5"),
                                                              QStringLiteral("p2")});
    atPoint.json.insert(QStringLiteral("at"), QStringLiteral("p2"));
    model.constraints.push_back(atPoint);
    model.constraints.push_back(constraint("k9", "equal", {QStringLiteral("c4"), QStringLiteral("c5")}));
    model.constraints.push_back(constraint("k10", "equal", {QStringLiteral("c5"), QStringLiteral("c4")}));
    return model;
  };
  for (const bool verticalFirst : {true, false}) {
    const std::vector<std::pair<QString, QString>> symbols = sketchConstraintSymbols(build(verticalFirst));
    const auto count = [&symbols](const char* entity, const char* type) {
      return std::count(symbols.begin(), symbols.end(),
                        std::make_pair(QString::fromLatin1(entity), QString::fromLatin1(type)));
    };
    CHECK(count("c3", "tangent") == 2);
    CHECK(count("c4", "tangent") == 1);
    CHECK(count("c5", "tangent") == 1);
    CHECK(count("p2", "tangent") == 1);
    // Equal as before: each line one "=", the second equality's at the
    // first line it names.
    CHECK(count("c4", "equal") + count("c5", "equal") == 3);
    CHECK(symbols.size() == 8u);
  }
}

int paperPrintTests() {
  failures = 0;
  tilePlanTests();
  sketchTileTests();
  sketchPdfTests();
  fitSymbolTests();
  emptySketchTests();
  pageRangeMapTests();
  paperSettingTests();
  listPagesTests();
  listPageBreakTests();
  listPageColumnsTests();
  listPageHeadingsTests();
  drawingPdfTests();
  drawingHiddenEdgePrintTests();
  waitForWorkTests();
  sheetPlacementTests();
  tangentPairPrintTests();
  return failures;
}
MITCAD_UNIT_TEST(paperPrintTests);
