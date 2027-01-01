// SPDX-License-Identifier: MIT
// The pictures of a simulation study's report (simulate/ReportPicture.hpp,
// mitcad#6974): the Include choices kept, and as the view is while they were
// never made; the values under the color bar and the card's room for them; the
// lines a surface hides left out; the picture's color bar in its corner and at
// its size; the same picture as a PDF and an SVG of its size with its texts and
// color bar as drawings; and the value table's rows. The colored faces as
// drawings against the colors at each pixel, the round values beside a bar that
// stands, the bar in files of its own and the whole of a wide view (mitcad#7830).
#include "UnitTests.hpp"
#include "simulate/ReportPicture.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>

#include <QByteArray>
#include <QColor>
#include <QFile>
#include <QFontMetrics>
#include <QGuiApplication>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QPainter>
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
  include.vertical = true;
  include.separateBar = true;
  ReportOffers offers;
  offers.minMax = false;
  keepReportInclude(include, offers);
  const ReportInclude kept = reportInclude(true, false);
  CHECK(!kept.meshEdges && !kept.minMax && kept.valueTable && kept.colorBar);
  CHECK(kept.corner == BarCorner::UpperRight && kept.barSize == 150);
  CHECK(kept.log() == QStringLiteral("color bar upper_right 150% vertical, separate color bar, value table"));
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

// Whether the values keep `gap` from each other and the ends, and no two have
// the same words.
bool apart(const std::vector<ScaleTick>& ticks, double gap) {
  double before = 0.0;
  QString said;
  for (const ScaleTick& tick : ticks) {
    if (tick.at - before < gap - 1e-9 || tick.text == said) {
      return false;
    }
    before = tick.at;
    said = tick.text;
  }
  return !ticks.empty() && 1.0 - before >= gap - 1e-9;
}

// The values beside a bar that stands 300 high, 20 for each (mitcad#7830).
void roundTickTests() {
  const auto textsOf = [](const std::vector<ScaleTick>& ticks) {
    QStringList texts;
    for (const ScaleTick& tick : ticks) {
      texts << tick.text;
    }
    return texts;
  };
  const double gap = 20.0 / 300.0;
  // The reported displacement, 0 to 0.194 mm: round, and at their places.
  ScaleSpan span;
  span.high = 0.194;
  const std::vector<ScaleTick> reported = roundTicks(span, 300.0, 20.0);
  CHECK(textsOf(reported) == QStringList({QStringLiteral("0.02"), QStringLiteral("0.04"), QStringLiteral("0.06"),
                                          QStringLiteral("0.08"), QStringLiteral("0.10"), QStringLiteral("0.12"),
                                          QStringLiteral("0.14"), QStringLiteral("0.16"), QStringLiteral("0.18")}));
  CHECK(apart(reported, gap) && about(reported[4].at, 0.1 / 0.194));
  // Through zero; next to nothing on a large value; tiny and huge ones.
  for (const auto& [low, high] : std::vector<std::pair<double, double>>{
           {-90.0, 40.0}, {1000.0, 1000.2}, {1.2e-9, 3.4e-9}, {2.1e8, 7.9e8}, {-3e-5, 1e-5}}) {
    span.low = low;
    span.high = high;
    CHECK(apart(roundTicks(span, 300.0, 20.0), gap));
  }
  // One value everywhere, and a bar without room.
  span.low = span.high;
  CHECK(roundTicks(span, 300.0, 20.0).empty());
  span.low = 0.0;
  CHECK(roundTicks(span, 15.0, 20.0).empty());
  // By logarithms: the powers of ten where many decades share the bar, 2 and 5
  // times them where few do, plain values within one.
  span.logarithmic = true;
  span.low = 1.0;
  span.high = 1e9;
  const std::vector<ScaleTick> decades = roundTicks(span, 300.0, 20.0);
  CHECK(apart(decades, gap) && decades.size() == 8 && about(decades[2].at, 3.0 / 9.0));
  span.high = 1000.0;
  CHECK(textsOf(roundTicks(span, 300.0, 20.0)).mid(0, 4) ==
        QStringList({QStringLiteral("2"), QStringLiteral("5"), QStringLiteral("10"), QStringLiteral("20")}));
  span.low = 2.0;
  span.high = 6.0;
  CHECK(roundTicks(span, 300.0, 20.0).size() >= 4 && apart(roundTicks(span, 300.0, 20.0), gap));
  // Bands: each one's middle value, or fewer.
  span = ScaleSpan();
  span.high = 100.0;
  span.bands = 5;
  CHECK(textsOf(roundTicks(span, 300.0, 20.0)) ==
        QStringList({QStringLiteral("10"), QStringLiteral("30"), QStringLiteral("50"), QStringLiteral("70"),
                     QStringLiteral("90")}));
  span.bands = 40;
  CHECK(apart(roundTicks(span, 300.0, 20.0), gap));
  // Under a bar that lies a narrow range has the digits that tell it apart, at
  // its ends too.
  ResultsMesh narrow = stress();
  narrow.min = 1000.0;
  narrow.max = 1000.2;
  const std::vector<ScaleTick> five = scaleTicks(narrow);
  CHECK(five.size() == 5 && five[0].text != five[1].text && five[3].text != five[4].text);
  CHECK(legendText(narrow).low != legendText(narrow).high);
}

// The card of a bar that stands: the highest value's color at its top, room for
// larger letters, and one value everywhere said once.
void tallBarTests() {
  LegendLook look = lookOf(stress(), false);
  look.vertical = true;
  look.span = scaleSpan(stress());
  fitLegend(look, 400.0);
  CHECK(look.ticks.size() > 5);
  const QSizeF size = legendSize(look);
  CHECK(size.height() <= 400.5 && size.height() > 300.0);
  const auto cardOf = [](const LegendLook& of) {
    const QSizeF card = legendSize(of);
    QImage image(static_cast<int>(std::ceil(card.width())), static_cast<int>(std::ceil(card.height())),
                 QImage::Format_RGB32);
    image.fill(Qt::white);
    QPainter painter(&image);
    drawLegend(painter, QPointF(0.0, 0.0), of);
    painter.end();
    return image;
  };
  // Down the middle of the bar: red, then green, then blue.
  const QImage image = cardOf(look);
  int red = -1;
  int green = -1;
  int blue = -1;
  for (int y = 0; y < image.height(); ++y) {
    const QColor color = image.pixelColor(17, y);
    red = red < 0 && color.red() > 200 && color.green() < 60 && color.blue() < 60 ? y : red;
    green = green < 0 && color.green() > 240 && color.red() < 30 && color.blue() < 30 ? y : green;
    blue = color.blue() > 200 && color.red() < 60 && color.green() < 60 ? y : blue;
  }
  CHECK(red >= 0 && green > red + 100 && blue > green + 100);
  LegendLook large = look;
  large.font.setPixelSize(2 * look.font.pixelSize());
  fitLegend(large, 400.0);
  CHECK(legendSize(large).height() <= 400.5 && large.ticks.size() < look.ticks.size());
  ResultsMesh same = stress();
  same.max = same.min;
  LegendLook one = lookOf(same, true);
  one.vertical = true;
  one.span = scaleSpan(same);
  fitLegend(one, 400.0);
  CHECK(one.ticks.empty() && one.text.low == one.text.high);
  // A notice and a load case do not make the card wider (mitcad#8158): they are
  // under each other, wrapped, and the bar leaves them their lines.
  ResultsMesh named = stress();
  named.title = QStringLiteral("Von Mises stress, Load case 1");
  named.quantityTitle = QStringLiteral("Von Mises stress");
  named.caseTitle = QStringLiteral("Load case: Load case 1");
  LegendLook stacked = lookOf(named, false);
  stacked.vertical = true;
  stacked.span = scaleSpan(named);
  stacked.text.notice = QStringLiteral("Simulation is experimental: check the results by hand before you build on them");
  fitLegend(stacked, 400.0);
  const QFontMetrics metrics(stacked.font);
  CHECK(legendSize(stacked).width() < 0.7 * metrics.horizontalAdvance(stacked.text.notice));
  CHECK(legendSize(stacked).height() <= 400.5 && stacked.ticks.size() > 1);
  LegendLook silent = stacked;
  silent.text.notice.clear();
  CHECK(legendSize(silent).height() + 2.0 * metrics.height() <= legendSize(stacked).height() + 1.0);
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

// The patches painted in their order on magenta.
QImage painted(const std::vector<FacePatch>& patches, const QSize& size) {
  QImage image(size, QImage::Format_RGB32);
  image.fill(QColor(255, 0, 255));
  QPainter painter(&image);
  painter.setPen(Qt::NoPen);
  for (const FacePatch& patch : patches) {
    painter.setBrush(patch.color);
    painter.drawPath(patch.path);
  }
  painter.end();
  return image;
}

bool alike(const QColor& a, const QColor& b, int by) {
  return std::abs(a.red() - b.red()) <= by && std::abs(a.green() - b.green()) <= by && std::abs(a.blue() - b.blue()) <= by;
}

void faceTests() {
  const QSize size(100, 100);
  const QColor blue(0, 0, 255);
  const QColor red(255, 0, 0);
  // One triangle of two colors: mixed at each pixel's middle, nothing outside.
  const std::vector<double> places = {10, 10, 5, 90, 10, 5, 10, 90, 5};
  QImage image = painted(visibleFaces(places, {0, 1, 2}, {blue, red, blue}, size, 0.1), size);
  bool mixed = true;
  for (int y = 12; y < 86; y += 3) {
    for (int x = 12; x + y < 96; x += 3) {
      const double share = (x + 0.5 - 10.0) / 80.0;
      const QColor wanted(static_cast<int>(std::lround(255.0 * share)), 0, static_cast<int>(std::lround(255.0 * (1.0 - share))));
      mixed = mixed && alike(image.pixelColor(x, y), wanted, 8);
    }
  }
  CHECK(mixed && image.pixelColor(80, 80) == QColor(255, 0, 255));
  // Of three quite different colors, as where bands meet.
  const QColor green(0, 255, 0);
  image = painted(visibleFaces(places, {0, 1, 2}, {blue, red, green}, size, 0.1), size);
  mixed = true;
  for (int y = 12; y < 86; y += 5) {
    for (int x = 12; x + y < 96; x += 5) {
      const double r = (x + 0.5 - 10.0) / 80.0;
      const double g = (y + 0.5 - 10.0) / 80.0;
      const QColor wanted(static_cast<int>(std::lround(255.0 * r)), static_cast<int>(std::lround(255.0 * g)),
                          static_cast<int>(std::lround(255.0 * (1.0 - r - g))));
      mixed = mixed && alike(image.pixelColor(x, y), wanted, 12);
    }
  }
  CHECK(mixed);
  // A square before another, listed first: the farther one shows beside it, and
  // is gone where the nearer covers it whole.
  const std::vector<double> squares = {40, 0, 1, 100, 0, 1, 100, 100, 1, 40, 100, 1,
                                       0,  0, 9, 80,  0, 9, 80,  100, 9, 0,  100, 9};
  const std::vector<QColor> two = {red, red, red, red, blue, blue, blue, blue};
  image = painted(visibleFaces(squares, {0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7}, two, size, 0.1), size);
  CHECK(alike(image.pixelColor(20, 50), blue, 2) && alike(image.pixelColor(60, 50), red, 2));
  const std::vector<double> behind = {0, 0, 1, 100, 0, 1, 100, 100, 1, 0, 100, 1,
                                      20, 20, 9, 60, 20, 9, 60, 60, 9, 20, 60, 9};
  for (const FacePatch& patch : visibleFaces(behind, {0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7}, two, size, 0.1)) {
    CHECK(alike(patch.color, red, 2));
  }
  // Two that go through each other, a deformed body into another: each before
  // the other on its own side of the line they share.
  const std::vector<double> crossed = {0, 0, 0, 100, 0, 10, 100, 100, 10, 0, 100, 0,
                                       0, 0, 10, 100, 0, 0, 100, 100, 0, 0, 100, 10};
  image = painted(visibleFaces(crossed, {0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7}, two, size, 0.05), size);
  int wrong = 0;
  for (int y = 1; y < 99; y += 2) {
    for (int x = 1; x < 99; x += 2) {
      const bool left = x < 50;
      wrong += std::abs(x - 50) > 3 && !alike(image.pixelColor(x, y), left ? red : blue, 2) ? 1 : 0;
    }
  }
  CHECK(wrong == 0);
  // A fine mesh of one color: in paths that a viewer reads, of 32767 points at
  // most.
  constexpr int kCells = 100; // to a side, of two pixels each
  std::vector<double> grid;
  std::vector<int> cells;
  for (int y = 0; y <= kCells; ++y) {
    for (int x = 0; x <= kCells; ++x) {
      grid.insert(grid.end(), {2.0 * x, 2.0 * y, 1.0});
      if (x < kCells && y < kCells) {
        const int corner = y * (kCells + 1) + x;
        cells.insert(cells.end(), {corner, corner + 1, corner + kCells + 2, corner, corner + kCells + 2, corner + kCells + 1});
      }
    }
  }
  const std::vector<FacePatch> fine =
      visibleFaces(grid, cells, std::vector<QColor>(grid.size() / 3, red), QSize(200, 200), 0.1);
  int points = 0;
  bool readable = true;
  for (const FacePatch& patch : fine) {
    points += patch.path.elementCount();
    readable = readable && patch.path.elementCount() <= 32767 && alike(patch.color, red, 2);
  }
  CHECK(readable && points > 32767);
  // Behind the eye, and a vertex there is not.
  std::vector<double> unknown = places;
  unknown[0] = std::nan("");
  CHECK(visibleFaces(unknown, {0, 1, 2}, {blue, red, blue}, size, 0.1).empty());
  CHECK(visibleFaces(places, {0, 1, 7}, {blue, red, blue}, size, 0.1).empty());

  // What was drawn before the faces, alone.
  QImage without(4, 4, QImage::Format_RGB32);
  without.fill(Qt::white);
  QImage whole = without;
  CHECK(whatDiffers(whole, without).isNull());
  whole.setPixelColor(2, 1, blue);
  const QImage over = whatDiffers(whole, without);
  CHECK(over.pixelColor(2, 1) == blue && over.pixelColor(0, 0).alpha() == 0);
}

// All that a view shows from side to side, whatever its shape and the screen's
// scale.
void sizeTests() {
  CHECK(reportPictureSize(QSize(1500, 750)) == QSize(1200, 600));
  CHECK(reportPictureSize(QSize(3000, 1500)) == reportPictureSize(QSize(1500, 750)));
  CHECK(reportPictureSize(QSize(500, 1000)) == QSize(600, 1200));
  CHECK(reportPictureSize(QSize(1600, 200)) == QSize(2400, 300));
  CHECK(reportPictureSize(QSize()) == QSize(1200, 800));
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

// Whether the faces of fileTests, from green at 50 to red at 550 of a picture 600
// wide, have their colors at every pixel of the row at 100, each channel within
// `by`; else the pixel farthest off is printed. White there: nothing drawn; a
// part of magenta: the scene behind shows through.
bool seamless(const QImage& image, double by, const char* what) {
  const double scale = image.width() / 600.0;
  const int row = static_cast<int>(100.0 * scale);
  double most = -1.0;
  int place = 0;
  for (int x = static_cast<int>(std::ceil(55.0 * scale)); x < static_cast<int>(545.0 * scale); ++x) {
    const double share = ((x + 0.5) / scale - 50.0) / 500.0;
    const QColor color = image.pixelColor(x, row);
    const double off = std::max({std::abs(color.red() - 200.0 * share), std::abs(color.green() - 160.0 * (1.0 - share)),
                                 std::abs(color.blue() - 0.0)});
    if (off > most) {
      most = off;
      place = x;
    }
  }
  if (most > by) {
    const QColor color = image.pixelColor(place, row);
    std::fprintf(stderr, "report_picture: %s, %d wide: farthest off by %.1f at %d,%d: %d %d %d\n", what, image.width(),
                 most, place, row, color.red(), color.green(), color.blue());
  }
  return most <= by;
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
  // The faces as drawings beside the scene's one image; what was before them
  // over them; the model without the color bar that has files of its own, while
  // the report's picture keeps it.
  ReportPicture split = made(BarCorner::LowerRight, 1.0);
  split.faces = visibleFaces({50, 50, 1, 550, 50, 1, 550, 150, 1, 50, 150, 1}, {0, 1, 2, 0, 2, 3},
                             {QColor(0, 160, 0), QColor(200, 0, 0), QColor(200, 0, 0), QColor(0, 160, 0)},
                             QSize(600, 400), 0.1);
  const QString apartPath = folder.filePath(QStringLiteral("apart.svg"));
  CHECK(!hasOwnBar(split) && writePictureSvg(split, apartPath, QStringLiteral("Stress")).isEmpty());
  CHECK(bytesOf(apartPath).contains("linearGradient") && bytesOf(apartPath).count("<image") == 1);
  split.separateBar = true;
  CHECK(hasOwnBar(split) && writePictureSvg(split, apartPath, QStringLiteral("Stress")).isEmpty());
  const QByteArray model = bytesOf(apartPath);
  CHECK(!model.contains("linearGradient") && !model.contains("Von Mises stress") && model.contains("Max 60 MPa"));
  CHECK(model.count("<image") == 1 && model.count("<path") > 40);
  // The faces' colors along a row of pixels, over all the seams of the flat
  // strips, where the magenta behind them must not show: drawn straight on an
  // image as in the report, and in the file as it is read again. At the
  // picture's size, and at that of a page on the screen, where a pixel is wider
  // than the line that closes a seam: there a trace of 2.4 % (6 of 255) is left.
  QSvgRenderer reader(model);
  CHECK(reader.isValid() && reader.viewBox() == QRect(0, 0, 600, 400));
  bool colored = true;
  for (const auto& [size, by] : std::vector<std::pair<QSize, double>>{{QSize(600, 400), 6.0}, {QSize(336, 224), 10.0}}) {
    QImage straight(size, QImage::Format_RGB32);
    straight.fill(Qt::white);
    QPainter painter(&straight);
    drawPicture(painter, QRectF(QPointF(0.0, 0.0), QSizeF(size)), split, 1.0);
    painter.end();
    QImage drawn(size, QImage::Format_RGB32);
    drawn.fill(Qt::white);
    painter.begin(&drawn);
    reader.render(&painter);
    painter.end();
    colored = seamless(straight, by, "straight") && colored;
    colored = seamless(drawn, by, "from the SVG") && colored;
  }
  CHECK(colored);
  if (!colored) {
    const auto first = model.lastIndexOf("<g ", model.indexOf("<path"));
    std::fprintf(stderr, "report_picture: the SVG's first faces:\n%s\n", model.mid(first, 1500).constData());
  }
  // The mesh edges of a fine mesh: in more than one path too.
  ReportPicture meshed = made(BarCorner::LowerRight, 1.0);
  meshed.legend.reset();
  meshed.labels.clear();
  meshed.lines.clear();
  for (int k = 0; k < 20000; ++k) {
    meshed.lines.emplace_back(0.0, 0.02 * k, 600.0, 0.02 * k);
  }
  const QString meshedPath = folder.filePath(QStringLiteral("meshed.svg"));
  CHECK(writePictureSvg(meshed, meshedPath, QStringLiteral("Stress")).isEmpty());
  CHECK(bytesOf(meshedPath).count("<path") == 3);
  const QString barPath = folder.filePath(QStringLiteral("bar.svg"));
  CHECK(writeBarSvg(split, barPath, QStringLiteral("Stress")).isEmpty());
  const QByteArray bar = bytesOf(barPath);
  CHECK(bar.contains("linearGradient") && bar.contains("Von Mises stress") && !bar.contains("<image") &&
        !bar.contains("Max 60 MPa"));
  const QString barPdf = folder.filePath(QStringLiteral("bar.pdf"));
  CHECK(writeBarPdf(split, barPdf, QStringLiteral("Stress")).isEmpty() && bytesOf(barPdf).startsWith("%PDF-"));
  CHECK(pixelPicture(split) == pixelPicture(picture));
  // Without a bar in the picture there is none to write.
  split.legend.reset();
  CHECK(!hasOwnBar(split) && !writeBarSvg(split, barPath, QString()).isEmpty());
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
  roundTickTests();
  tallBarTests();
  lineTests();
  faceTests();
  sizeTests();
  pictureTests();
  fileTests();
  valueTests();
  return failures;
}
MITCAD_UNIT_TEST(reportPictureTests);
