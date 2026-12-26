// SPDX-License-Identifier: MIT
// The pictures of a simulation study's report (simulate/ReportPicture.hpp,
// mitcad#6974): the Include choices kept, and as the view is while they were
// never made; the values under the color bar and the card's room for them; the
// lines a surface hides left out; the picture's color bar in its corner and at
// its size; the same picture as a PDF and an SVG of its size with its texts and
// color bar as drawings; and the value table's rows.
#include "UnitTests.hpp"
#include "simulate/ReportPicture.hpp"

#include <cmath>
#include <cstdio>

#include <QByteArray>
#include <QColor>
#include <QFile>
#include <QGuiApplication>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QRegularExpression>
#include <QSettings>
#include <QSvgRenderer>
#include <QTemporaryDir>

namespace {

using namespace mitcad::simulate;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "report_picture.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool about(double a, double b, double by = 1e-6) { return std::abs(a - b) <= by; }

ResultsMesh stress() {
  ResultsMesh mesh = ResultsMesh::of(QJsonObject{{QStringLiteral("study"), QStringLiteral("Bracket")},
                                      {QStringLiteral("solved"), true},
                                      {QStringLiteral("current"), true},
                                      {QStringLiteral("quantity"), QStringLiteral("von_mises")},
                                      {QStringLiteral("unit"), QStringLiteral("MPa")},
                                      {QStringLiteral("scale"), 1.0},
                                      {QStringLiteral("min"), 0.0},
                                      {QStringLiteral("max"), 60.0},
                                      {QStringLiteral("points"), QJsonArray{0, 0, 0, 1, 0, 0, 1, 1, 0}},
                                      {QStringLiteral("values"), QJsonArray{0.0, 20.0, 60.0}},
                                      {QStringLiteral("triangles"), QJsonArray{0, 1, 2}}});
  mesh.title = QStringLiteral("Von Mises stress");
  return mesh;
}

void includeTests() {
  QSettings().remove(QStringLiteral("simulate/report"));
  // Never chosen: as the view is, with the color bar.
  ReportInclude include = reportInclude(true, false);
  CHECK(include.meshEdges && !include.minMax && include.colorBar && !include.valueTable);
  CHECK(include.corner == BarCorner::LowerLeft && include.barSize == 100);
  CHECK(!reportInclude(false, true).meshEdges && reportInclude(false, true).minMax);
  // Chosen: kept, whatever the view has then. What was not offered is not.
  include.meshEdges = false;
  include.minMax = true;
  include.valueTable = true;
  include.corner = BarCorner::UpperRight;
  include.barSize = 150;
  ReportOffers offers;
  offers.minMax = false;
  keepReportInclude(include, offers);
  const ReportInclude kept = reportInclude(true, false);
  CHECK(!kept.meshEdges && !kept.minMax && kept.valueTable && kept.colorBar);
  CHECK(kept.corner == BarCorner::UpperRight && kept.barSize == 150);
  CHECK(kept.log() == QStringLiteral("color bar upper_right 150%, value table"));
  for (const BarCorner corner :
       {BarCorner::LowerLeft, BarCorner::LowerRight, BarCorner::UpperLeft, BarCorner::UpperRight}) {
    CHECK(barCornerOf(barCornerKey(corner)) == corner);
  }
  ReportInclude bare;
  bare.colorBar = false;
  bare.minMax = false;
  CHECK(bare.log() == QStringLiteral("the shape alone"));
  QSettings().remove(QStringLiteral("simulate/report"));
}

LegendLook lookOf(const ResultsMesh& mesh, bool ticks) {
  LegendLook look;
  look.text = legendText(mesh);
  look.hasScale = mesh.hasScale();
  look.bands = mesh.bands;
  look.stops = {QColor(0, 0, 255), QColor(0, 255, 0), QColor(255, 0, 0)};
  look.palette = QGuiApplication::palette();
  look.quiet = QColor(Qt::gray);
  look.font = pictureFont(QGuiApplication::font());
  if (ticks) {
    look.ticks = scaleTicks(mesh);
  }
  return look;
}

void tickTests() {
  // Five between the ends of smooth colors, 0 to 60.
  ResultsMesh mesh = stress();
  std::vector<ScaleTick> ticks = scaleTicks(mesh);
  CHECK(ticks.size() == 5);
  if (ticks.size() == 5) {
    CHECK(about(ticks[0].at, 1.0 / 6.0) && ticks[0].text == QStringLiteral("10"));
    CHECK(about(ticks[2].at, 0.5) && ticks[2].text == QStringLiteral("30"));
    CHECK(ticks[4].text == QStringLiteral("50"));
  }
  // One per band, at its middle; over a fixed range its own values.
  mesh.bands = 3;
  mesh.fixedRange = true;
  mesh.rangeMin = 0.0;
  mesh.rangeMax = 120.0;
  ticks = scaleTicks(mesh);
  CHECK(ticks.size() == 3);
  if (ticks.size() == 3) {
    CHECK(about(ticks[0].at, 1.0 / 6.0) && ticks[0].text == QStringLiteral("20"));
    CHECK(ticks[1].text == QStringLiteral("60") && ticks[2].text == QStringLiteral("100"));
  }
  // By the logarithms where the colors are (a life in cycles).
  ResultsMesh life = stress();
  life.unit = QStringLiteral("cycles");
  life.logarithmic = true;
  life.min = 1.0;
  life.max = 1e6;
  ticks = scaleTicks(life);
  CHECK(ticks.size() == 5 && ticks[2].text == cyclesText(1000.0));
  // One value everywhere has none between.
  ResultsMesh flat = stress();
  flat.max = flat.min;
  CHECK(scaleTicks(flat).empty());
  // The card has a row for them, and is wide enough for each number.
  const QSizeF without = legendSize(lookOf(stress(), false));
  const QSizeF with = legendSize(lookOf(stress(), true));
  CHECK(with.height() > without.height() && with.width() >= without.width());
}

void lineTests() {
  // A square of 60 pixels at depth 10 in a picture of 100, and lines before,
  // on, behind and past it.
  const std::vector<double> places = {20, 20, 10, 80, 20, 10, 80, 80, 10, 20, 80, 10, // the square
                                      5,  50, 5,  95, 50, 5,                          // before it
                                      5,  40, 20, 95, 40, 20,                         // behind it
                                      20, 60, 10, 80, 60, 10,                         // on it
                                      -50, 5, 20, 150, 5, 20};                        // past the picture
  const std::vector<int> square = {0, 1, 2, 0, 2, 3};
  const QSize size(100, 100);
  const auto length = [](const std::vector<QLineF>& lines) {
    double sum = 0.0;
    for (const QLineF& line : lines) {
      sum += line.length();
    }
    return sum;
  };
  CHECK(about(length(visibleLines(places, square, {4, 5}, size, 0.5)), 90.0, 1e-6));
  const std::vector<QLineF> behind = visibleLines(places, square, {6, 7}, size, 0.5);
  CHECK(behind.size() == 2 && about(length(behind), 30.0, 4.0));
  CHECK(about(length(visibleLines(places, square, {8, 9}, size, 0.5)), 60.0, 1e-6));
  // The square's own border.
  CHECK(about(length(visibleLines(places, square, {0, 1, 1, 2, 2, 3, 3, 0}, size, 0.5)), 240.0, 1e-6));
  // Clipped to the picture.
  const std::vector<QLineF> clipped = visibleLines(places, square, {10, 11}, size, 0.5);
  CHECK(clipped.size() == 1 && about(length(clipped), 100.0, 1e-6));
  // A vertex behind the eye, and one that is not there.
  std::vector<double> unknown = places;
  unknown[12] = std::nan("");
  CHECK(visibleLines(unknown, square, {4, 5}, size, 0.5).empty());
  CHECK(visibleLines(places, square, {0, 99}, size, 0.5).empty());
}

ReportPicture made(BarCorner corner, double scale) {
  ReportPicture picture;
  picture.surface = QImage(600, 400, QImage::Format_RGB32);
  picture.surface.fill(QColor(255, 0, 255));
  picture.image = picture.surface;
  picture.lines = {QLineF(100, 200, 300, 200), QLineF(300, 200, 300, 250)};
  picture.lineColor = QColor(1, 2, 3);
  picture.font = pictureFont(QGuiApplication::font());
  picture.palette = QGuiApplication::palette();
  PictureLabel label;
  label.text = QStringLiteral("Max 60 MPa");
  label.at = QPointF(300, 200);
  label.mark = mitcad::ViewMark::Dot;
  label.markColor = QColor(255, 0, 0);
  picture.labels = {label};
  picture.legend = lookOf(stress(), true);
  picture.corner = corner;
  picture.barScale = scale;
  return picture;
}

// The box of what the bar changed on the plain picture, the label left out.
QRect barBox(ReportPicture picture) {
  picture.labels.clear();
  const QImage drawn = pixelPicture(picture);
  QRect box;
  for (int y = 0; y < drawn.height(); ++y) {
    for (int x = 0; x < drawn.width(); ++x) {
      if (drawn.pixel(x, y) != picture.image.pixel(x, y)) {
        box = box.united(QRect(x, y, 1, 1));
      }
    }
  }
  return box;
}

void pictureTests() {
  const QSizeF card = legendSize(lookOf(stress(), true));
  const QRect lowerLeft = barBox(made(BarCorner::LowerLeft, 1.0));
  CHECK(lowerLeft.left() < 20 && lowerLeft.bottom() > 380);
  CHECK(about(lowerLeft.width(), card.width(), 4.0) && about(lowerLeft.height(), card.height(), 4.0));
  const QRect upperRight = barBox(made(BarCorner::UpperRight, 1.0));
  CHECK(upperRight.right() > 580 && upperRight.top() < 20);
  // Half its size, and never past the picture.
  const QRect half = barBox(made(BarCorner::LowerLeft, 0.5));
  CHECK(about(half.width(), card.width() / 2.0, 4.0));
  const QRect largest = barBox(made(BarCorner::LowerLeft, 50.0));
  CHECK(QRect(0, 0, 600, 400).contains(largest) && largest.width() > half.width());
  // Without the bar and the labels nothing is drawn over the picture.
  ReportPicture plain = made(BarCorner::LowerLeft, 1.0);
  plain.legend.reset();
  CHECK(barBox(plain).isNull());
  // The mark at the label's point.
  CHECK(pixelPicture(made(BarCorner::LowerLeft, 1.0)).pixelColor(300, 200) == QColor(255, 0, 0));
}

QByteArray bytesOf(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

void fileTests() {
  const QTemporaryDir folder;
  CHECK(folder.isValid());
  const ReportPicture picture = made(BarCorner::LowerRight, 1.0);
  const QString svgPath = folder.filePath(QStringLiteral("view.svg"));
  CHECK(writePictureSvg(picture, svgPath, QStringLiteral("Stress")).isEmpty());
  const QByteArray svg = bytesOf(svgPath);
  // Cropped to the picture; one image, the texts as texts, the smooth bar as a
  // gradient.
  CHECK(svg.contains("viewBox=\"0 0 600 400\""));
  CHECK(svg.count("<image") == 1);
  CHECK(svg.contains("<text") && svg.contains("Von Mises stress") && svg.contains(">30<"));
  CHECK(svg.contains("linearGradient"));
  QSvgRenderer renderer(svg);
  CHECK(renderer.isValid() && renderer.viewBox() == QRect(0, 0, 600, 400));
  const QString pdfPath = folder.filePath(QStringLiteral("view.pdf"));
  CHECK(writePicturePdf(picture, pdfPath, QStringLiteral("Stress")).isEmpty());
  const QByteArray pdf = bytesOf(pdfPath);
  CHECK(pdf.startsWith("%PDF-") && pdf.trimmed().endsWith("%%EOF"));
  // 600 x 400 pixels are 450 x 300 points; the letters are a font's.
  static const QRegularExpression page(QStringLiteral("/MediaBox \\[ ?0 0 450[.0]* 300[.0]* ?\\]"));
  CHECK(page.match(QString::fromLatin1(pdf)).hasMatch());
  CHECK(pdf.contains("/Font"));
  // A folder that is not there: why, and no file.
  CHECK(!writePicturePdf(picture, folder.filePath(QStringLiteral("none/view.pdf")), QString()).isEmpty());
  CHECK(!writePictureSvg(picture, folder.filePath(QStringLiteral("none/view.svg")), QString()).isEmpty());
}

void valueTests() {
  ResultsMesh mesh = stress();
  ResultsProbe inside;
  inside.name = QStringLiteral("P1");
  inside.value = 12.5;
  inside.hasValue = true;
  ResultsProbe outside;
  outside.name = QStringLiteral("P2");
  mesh.probes = {inside, outside};
  const auto rows = reportValues(mesh);
  CHECK(rows.size() == 4);
  if (rows.size() == 4) {
    CHECK(rows[0].first == QStringLiteral("Lowest") && rows[0].second == legendValue(0.0, mesh.unit));
    CHECK(rows[1].first == QStringLiteral("Highest") && rows[1].second == legendValue(60.0, mesh.unit));
    CHECK(rows[2].first == QStringLiteral("P1") && rows[2].second == legendValue(12.5, mesh.unit));
    CHECK(rows[3].second == QStringLiteral("outside the bodies"));
  }
  CHECK(reportValues(ResultsMesh()).empty());
}

} // namespace

int reportPictureTests() {
  failures = 0;
  includeTests();
  tickTests();
  lineTests();
  pictureTests();
  fileTests();
  valueTests();
  return failures;
}
MITCAD_UNIT_TEST(reportPictureTests);
