// SPDX-License-Identifier: MIT
// A drawing's sheet (mitcad#707) on Qt's offscreen platform: a wheel zoom
// or a pan kept when the model's next answer brings a sheet of the same
// size, the whole sheet fitted for another size (mitcad#751); the sheet
// itself painted from its picture while the pointer only moves over it
// (mitcad#759), shown moved and scaled while the wheel zooms and the
// middle button pans, painted again when the motion ends, for the zoom's
// resolution, for what comes into sight and for a new sheet (mitcad#3390);
// a section's line's and a break's
// clicks snapped to points, a section's second to 45 degrees, Shift as
// clicked (mitcad#1362); the hover's and the picks' marks as wide as the
// line they mark at two zooms (mitcad#1618), a tilted circle's along its
// ellipse (mitcad#6148); hidden-edge dashes painted
// where the paper has them at every zoom, the one-pixel minimum too
// (mitcad#2477); shaded faces painted in their colours by their gradients,
// without seams between them (mitcad#2660); shaded views kept as layers
// painted on workers and reused by their keys (mitcad#4558).
#include "UnitTests.hpp"
#include "drawings/DrawingSheetView.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <initializer_list>
#include <optional>
#include <utility>

#include <QApplication>
#include <QColor>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QThread>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPainter>
#include <QPen>
#include <QPixmap>
#include <QPoint>
#include <QPointF>
#include <QVector>
#include <QWheelEvent>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_sheet_view.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool same(const QPointF& a, const QPointF& b) { return std::abs(a.x() - b.x()) < 1e-9 && std::abs(a.y() - b.y()) < 1e-9; }

QJsonArray xy(double x, double y) { return QJsonArray{x, y}; }

// A sheet as the `drawing` query gives it: a view's box with a thick line,
// a filled square and a text in its group.
QJsonObject sheetOf(double width, double height) {
  QJsonArray line;
  line.append(xy(20.0, 20.0));
  line.append(xy(120.0, 20.0));
  QJsonArray square;
  square.append(xy(40.0, 30.0));
  square.append(xy(70.0, 30.0));
  square.append(xy(70.0, 50.0));
  square.append(xy(40.0, 50.0));
  QJsonArray items;
  items.append(QJsonObject{{QStringLiteral("line"), line}, {QStringLiteral("pen"), QStringLiteral("thick")}});
  items.append(QJsonObject{{QStringLiteral("fill"), square}});
  items.append(QJsonObject{{QStringLiteral("text"), QStringLiteral("A")},
                           {QStringLiteral("at"), xy(30.0, 30.0)},
                           {QStringLiteral("height"), 3.5},
                           {QStringLiteral("angle"), 0.0},
                           {QStringLiteral("anchor"), QStringLiteral("start")}});
  QJsonArray groups;
  groups.append(QJsonObject{{QStringLiteral("id"), QStringLiteral("V1")}, {QStringLiteral("items"), items}});
  QJsonArray box;
  box.append(xy(20.0, 10.0));
  box.append(xy(120.0, 60.0));
  QJsonArray views;
  views.append(QJsonObject{{QStringLiteral("id"), 1}, {QStringLiteral("type"), QStringLiteral("base")}, {QStringLiteral("box"), box}});
  return {{QStringLiteral("width"), width},
          {QStringLiteral("height"), height},
          {QStringLiteral("views"), views},
          {QStringLiteral("annotations"), QJsonArray()},
          {QStringLiteral("groups"), groups}};
}

void wheel(QWidget& widget, const QPointF& at, int steps) {
  QWheelEvent event(at, widget.mapToGlobal(at), QPoint(), QPoint(0, 120 * steps), Qt::NoButton, Qt::NoModifier,
                    Qt::NoScrollPhase, false);
  QApplication::sendEvent(&widget, &event);
}

void mouse(QWidget& widget, QEvent::Type type, const QPointF& at, Qt::MouseButton button, Qt::MouseButtons buttons,
           Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  QMouseEvent event(type, at, widget.mapToGlobal(at), button, buttons, modifiers);
  QApplication::sendEvent(&widget, &event);
}

// Runs the event loop (the sheet's timers) until `done`, 3 s at most.
bool waitUntil(const std::function<bool()>& done) {
  QElapsedTimer clock;
  clock.start();
  while (!done()) {
    if (clock.elapsed() > 3000) {
      return false;
    }
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    QThread::msleep(10);
  }
  return true;
}

// How many pixels of two pictures of a size differ by more than
// `tolerance` in a channel; all of them for pictures of other sizes.
int differentPixels(const QImage& a, const QImage& b, int tolerance) {
  if (a.size() != b.size()) {
    return a.width() * a.height();
  }
  int count = 0;
  for (int y = 0; y < a.height(); ++y) {
    for (int x = 0; x < a.width(); ++x) {
      const QRgb p = a.pixel(x, y);
      const QRgb q = b.pixel(x, y);
      if (std::abs(qRed(p) - qRed(q)) > tolerance || std::abs(qGreen(p) - qGreen(q)) > tolerance ||
          std::abs(qBlue(p) - qBlue(q)) > tolerance) {
        ++count;
      }
    }
  }
  return count;
}

bool closeTo(const QPointF& a, const QPointF& b) { return std::abs(a.x() - b.x()) < 1e-6 && std::abs(a.y() - b.y()) < 1e-6; }

// The pens' table as the `drawing` query gives it (core/model-drawing's
// Pen table): the hidden edges' narrow dashed line, a narrow chain line
// and a wide continuous one.
QJsonObject penTable() {
  return {{QStringLiteral("hidden"),
           QJsonObject{{QStringLiteral("width"), 0.18}, {QStringLiteral("dashes"), QJsonArray{3.0, 1.0}}}},
          {QStringLiteral("chain"),
           QJsonObject{{QStringLiteral("width"), 0.18}, {QStringLiteral("dashes"), QJsonArray{12.0, 1.5, 0.5, 1.5}}}},
          {QStringLiteral("thick"), QJsonObject{{QStringLiteral("width"), 0.35}}}};
}

// The stretches of a line from 0 to `length` (sheet mm) a pen paints with
// its round caps: each dash of its pattern (in its widths, from its
// offset) whose middle is on the line, and half its width more at each
// end.
QVector<QPointF> paintedDashes(const QPen& pen, double length) {
  QVector<QPointF> out;
  const double width = pen.widthF();
  const QVector<qreal> pattern = pen.dashPattern();
  double period = 0.0;
  for (const qreal d : pattern) {
    period += d * width;
  }
  if (period <= 0.0) {
    return out;
  }
  const double offset = pen.dashOffset() * width;
  for (double from = -std::ceil(offset / period + 1.0) * period - offset; from < length + period; from += period) {
    double at = from;
    for (int i = 0; i + 1 < pattern.size(); i += 2) {
      const double end = at + pattern[i] * width;
      const double middle = (at + end) / 2.0;
      if (middle >= 0.0 && middle < length) {
        out.append(QPointF(at - width / 2.0, end + width / 2.0));
      }
      at = end + pattern[i + 1] * width;
    }
  }
  return out;
}

bool sameDashes(const QVector<QPointF>& a, const QVector<QPointF>& b, double tolerance) {
  if (a.size() != b.size()) {
    return false;
  }
  for (int i = 0; i < a.size(); ++i) {
    if (std::abs(a[i].x() - b[i].x()) > tolerance || std::abs(a[i].y() - b[i].y()) > tolerance) {
      return false;
    }
  }
  return true;
}

// The runs of ink along row `y` of an image: each run's first and last
// pixel.
QVector<QPoint> inkRuns(const QImage& image, int y) {
  QVector<QPoint> runs;
  int start = -1;
  for (int x = 0; x < image.width(); ++x) {
    const bool ink = qGray(image.pixel(x, y)) < 160;
    if (ink && start < 0) {
      start = x;
    } else if (!ink && start >= 0) {
      runs.append(QPoint(start, x - 1));
      start = -1;
    }
  }
  if (start >= 0) {
    runs.append(QPoint(start, image.width() - 1));
  }
  return runs;
}

// A shaded face as the `drawing` query gives it (mitcad#2660): a polygon
// with its gradient, `colors[0]` at `from` and `colors[1]` at `to`.
QJsonObject shadeItem(const QJsonArray& points, const QJsonArray& from, const QJsonArray& to, const QJsonArray& first,
                      const QJsonArray& second) {
  return {{QStringLiteral("shade"), points},
          {QStringLiteral("from"), from},
          {QStringLiteral("to"), to},
          {QStringLiteral("colors"), QJsonArray{first, second}}};
}

// Shaded faces in their bodies' colours (mitcad#2660, GitHub #728): a
// face lit from dark red on its left to light red on its right, a blue
// one, and a green square of two triangles whose shared side shows no
// seam of the paper.
void shadeTests() {
  using mitcad::drawings::DrawingSheetView;
  QJsonArray items;
  items.append(shadeItem(QJsonArray{xy(40.0, 30.0), xy(80.0, 30.0), xy(80.0, 60.0), xy(40.0, 60.0)}, xy(40.0, 0.0),
                         xy(80.0, 0.0), QJsonArray{0.3, 0.02, 0.02}, QJsonArray{0.95, 0.1, 0.1}));
  items.append(shadeItem(QJsonArray{xy(100.0, 30.0), xy(140.0, 30.0), xy(140.0, 60.0), xy(100.0, 60.0)}, xy(0.0, 0.0),
                         xy(0.0, 0.0), QJsonArray{0.1, 0.2, 0.9}, QJsonArray{0.1, 0.2, 0.9}));
  const QJsonArray green{0.2, 0.7, 0.2};
  items.append(shadeItem(QJsonArray{xy(160.0, 30.0), xy(200.0, 30.0), xy(200.0, 70.0)}, xy(0.0, 0.0), xy(0.0, 0.0),
                         green, green));
  items.append(shadeItem(QJsonArray{xy(160.0, 30.0), xy(200.0, 70.0), xy(160.0, 70.0)}, xy(0.0, 0.0), xy(0.0, 0.0),
                         green, green));
  QJsonArray groups;
  groups.append(QJsonObject{{QStringLiteral("id"), QStringLiteral("V1")}, {QStringLiteral("items"), items}});
  QJsonArray box;
  box.append(xy(40.0, 30.0));
  box.append(xy(200.0, 70.0));
  QJsonArray views;
  views.append(QJsonObject{{QStringLiteral("id"), 1}, {QStringLiteral("type"), QStringLiteral("base")}, {QStringLiteral("box"), box}});
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet({{QStringLiteral("width"), 297.0},
                  {QStringLiteral("height"), 210.0},
                  {QStringLiteral("views"), views},
                  {QStringLiteral("annotations"), QJsonArray()},
                  {QStringLiteral("groups"), groups}});
  const QImage image = sheet.grab().toImage();
  const auto at = [&image, &sheet](double x, double y) {
    return QColor(image.pixel(sheet.toWidget(QPointF(x, y)).toPoint()));
  };
  // The red face: red throughout, darker on its left than on its right.
  const QColor left = at(43.0, 45.0);
  const QColor right = at(77.0, 45.0);
  CHECK(left.red() > left.green() + 30 && left.red() > left.blue() + 30);
  CHECK(right.red() > right.green() + 100 && right.red() > right.blue() + 100);
  CHECK(right.red() > left.red() + 60);
  // Between them, in between.
  const QColor middle = at(60.0, 45.0);
  CHECK(middle.red() > left.red() + 20 && middle.red() < right.red() - 20);
  // The blue face: blue.
  const QColor blue = at(120.0, 45.0);
  CHECK(blue.blue() > blue.red() + 100 && blue.blue() > blue.green() + 100);
  // The green square: its diagonal as green as the rest of it.
  const QColor inside = at(170.0, 60.0);
  CHECK(inside.green() > inside.red() + 80);
  for (double t : {0.25, 0.5, 0.75}) {
    const QColor seam = at(160.0 + 40.0 * t, 30.0 + 40.0 * t);
    CHECK(std::abs(seam.red() - inside.red()) <= 8 && std::abs(seam.green() - inside.green()) <= 8 &&
          std::abs(seam.blue() - inside.blue()) <= 8);
  }
}

// A shaded view's group as the `drawing` query gives it to an asker that
// holds shaded views (mitcad#4558): its four areas (a red face, a blue one
// and a green square of two triangles, as shadeTests has them, or all in
// `paint`) keyed `key`, then a line; with `kept`, the areas left out.
QJsonObject keyedShadeGroup(const QString& key, bool kept, const QJsonArray& paint = {}) {
  const auto colour = [&paint](const QJsonArray& own) { return paint.isEmpty() ? own : paint; };
  QJsonArray items;
  if (!kept) {
    items.append(shadeItem(QJsonArray{xy(40.0, 30.0), xy(80.0, 30.0), xy(80.0, 60.0), xy(40.0, 60.0)}, xy(40.0, 0.0),
                           xy(80.0, 0.0), colour(QJsonArray{0.3, 0.02, 0.02}), colour(QJsonArray{0.95, 0.1, 0.1})));
    items.append(shadeItem(QJsonArray{xy(100.0, 30.0), xy(140.0, 30.0), xy(140.0, 60.0), xy(100.0, 60.0)},
                           xy(0.0, 0.0), xy(0.0, 0.0), colour(QJsonArray{0.1, 0.2, 0.9}),
                           colour(QJsonArray{0.1, 0.2, 0.9})));
    const QJsonArray green = colour(QJsonArray{0.2, 0.7, 0.2});
    items.append(shadeItem(QJsonArray{xy(160.0, 30.0), xy(200.0, 30.0), xy(200.0, 70.0)}, xy(0.0, 0.0),
                           xy(0.0, 0.0), green, green));
    items.append(shadeItem(QJsonArray{xy(160.0, 30.0), xy(200.0, 70.0), xy(160.0, 70.0)}, xy(0.0, 0.0),
                           xy(0.0, 0.0), green, green));
  }
  items.append(QJsonObject{{QStringLiteral("line"), QJsonArray{xy(40.0, 80.0), xy(200.0, 80.0)}},
                           {QStringLiteral("pen"), QStringLiteral("thick")}});
  QJsonObject group{{QStringLiteral("id"), QStringLiteral("view-iso")},
                    {QStringLiteral("class"), QStringLiteral("view")},
                    {QStringLiteral("items"), items},
                    {QStringLiteral("shade_key"), key},
                    {QStringLiteral("shade_count"), 4}};
  if (kept) {
    group.insert(QStringLiteral("shades_kept"), true);
  }
  return group;
}

QJsonObject keyedShadeSheet(const QJsonObject& group) {
  QJsonArray box;
  box.append(xy(40.0, 30.0));
  box.append(xy(200.0, 80.0));
  QJsonArray views;
  views.append(QJsonObject{{QStringLiteral("id"), 1}, {QStringLiteral("type"), QStringLiteral("base")},
                           {QStringLiteral("box"), box}});
  return {{QStringLiteral("width"), 297.0},
          {QStringLiteral("height"), 210.0},
          {QStringLiteral("views"), views},
          {QStringLiteral("annotations"), QJsonArray()},
          {QStringLiteral("groups"), QJsonArray{group}}};
}

// Shaded views kept as layers (mitcad#4558): the areas of a group with
// enough of them read and painted on a worker, shown as painting them with
// the lines shows them; an answer that leaves them out (an annotation's
// edit) reuses the layer without painting an area; another key paints
// anew; areas left out that are not held ask for the sheet again.
void shadeLayerTests() {
  using mitcad::drawings::DrawingSheetView;
  // Painted with the lines, as before: what the layers must show.
  DrawingSheetView::setLayeredShades(1000000);
  QImage direct;
  {
    DrawingSheetView plain;
    plain.resize(800, 600);
    plain.show();
    plain.setSheet(keyedShadeSheet(keyedShadeGroup(QStringLiteral("k1"), false)));
    direct = plain.grab().toImage();
    CHECK(plain.shadeLayerPaints() == 0);
    CHECK(plain.knownShading().isEmpty());
  }
  DrawingSheetView::setLayeredShades(2);
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  int missing = 0;
  QObject::connect(&sheet, &DrawingSheetView::shadingMissing, &sheet, [&missing] { ++missing; });
  sheet.setShadeScope(QStringLiteral("D1/0"));
  sheet.setSheet(keyedShadeSheet(keyedShadeGroup(QStringLiteral("k1"), false)));
  CHECK(sheet.knownShading() == QJsonObject({{QStringLiteral("view-iso"), QStringLiteral("k1")}}));
  // Painted on a worker, then the sheet's picture again with it.
  const auto layered = [&sheet] {
    const QPixmap shown = sheet.grab();
    return !shown.isNull() && sheet.shadeLayersPending() == 0;
  };
  CHECK(waitUntil(layered));
  const int layerPaints = sheet.shadeLayerPaints();
  CHECK(layerPaints >= 1);
  const QImage first = sheet.grab().toImage();
  CHECK(differentPixels(first, direct, 8) < first.width() * first.height() / 2000);
  const auto at = [&sheet](const QImage& image, double x, double y) {
    return QColor(image.pixel(sheet.toWidget(QPointF(x, y)).toPoint()));
  };
  const QColor red = at(first, 77.0, 45.0);
  CHECK(red.red() > red.green() + 100 && red.red() > red.blue() + 100);
  const QColor blue = at(first, 120.0, 45.0);
  CHECK(blue.blue() > blue.red() + 100);

  // An annotation's edit: the areas left out, the layer reused as it is.
  const int paints = sheet.sheetPaints();
  sheet.setSheet(keyedShadeSheet(keyedShadeGroup(QStringLiteral("k1"), true)));
  CHECK(sheet.shadeLayersPending() == 0);
  const QImage kept = sheet.grab().toImage();
  CHECK(sheet.sheetPaints() == paints + 1);
  CHECK(sheet.shadeLayerPaints() == layerPaints);
  CHECK(differentPixels(kept, first, 8) == 0);
  CHECK(missing == 0);

  // Another key (a new appearance): painted anew, in its own paint.
  sheet.setSheet(keyedShadeSheet(keyedShadeGroup(QStringLiteral("k2"), false, QJsonArray{0.1, 0.8, 0.1})));
  CHECK(sheet.knownShading() == QJsonObject({{QStringLiteral("view-iso"), QStringLiteral("k2")}}));
  CHECK(waitUntil(layered));
  CHECK(sheet.shadeLayerPaints() > layerPaints);
  const QColor green = at(sheet.grab().toImage(), 77.0, 45.0);
  CHECK(green.green() > green.red() + 100);

  // Left out but not held (another key): asked again.
  sheet.setSheet(keyedShadeSheet(keyedShadeGroup(QStringLiteral("k9"), true)));
  CHECK(waitUntil([&missing] { return missing == 1; }));
  CHECK(sheet.knownShading().isEmpty());
  DrawingSheetView::setLayeredShades(0);
}

// At full-sheet zoom the narrow center mark keeps less ink than an outline,
// even though both nominal strokes are under one pixel (mitcad#4258).
void centerMarkPaintTests() {
  using mitcad::drawings::DrawingSheetView;
  const auto lineGroup = [](const QString& groupClass, const QString& pen, double y) {
    const QJsonObject line{{QStringLiteral("line"), QJsonArray{xy(40.0, y), xy(100.0, y)}},
                           {QStringLiteral("pen"), pen}};
    return QJsonObject{{QStringLiteral("class"), groupClass}, {QStringLiteral("items"), QJsonArray{line}}};
  };
  DrawingSheetView sheet;
  sheet.resize(680, 480);
  sheet.show();
  const QJsonArray groups{lineGroup(QStringLiteral("view"), QStringLiteral("thick"), 30.0),
                          lineGroup(QStringLiteral("center-mark"), QStringLiteral("thin"), 50.0),
                          lineGroup(QStringLiteral("dimension"), QStringLiteral("thin"), 70.0)};
  sheet.setSheet({{QStringLiteral("width"), 420.0},
                  {QStringLiteral("height"), 297.0},
                  {QStringLiteral("pens"), penTable()},
                  {QStringLiteral("groups"), groups}});
  CHECK(sheet.zoom() < 1.0 / 0.35);
  const QPixmap picture = sheet.grab();
  const QImage image = picture.toImage();
  const auto inkAt = [&](double y) {
    const QPoint at = (sheet.toWidget(QPointF(70.0, y)) * picture.devicePixelRatio()).toPoint();
    const int radius = static_cast<int>(std::ceil(2.0 * picture.devicePixelRatio()));
    int ink = 0;
    for (int dy = -radius; dy <= radius; ++dy) {
      ink += 255 - qGray(image.pixel(at.x(), at.y() + dy));
    }
    return ink;
  };
  const int outline = inkAt(30.0);
  const int mark = inkAt(50.0);
  const int dimension = inkAt(70.0);
  CHECK(outline > 0);
  CHECK(mark > outline / 3 && mark < outline * 3 / 4);
  CHECK(std::abs(dimension - outline) <= 4);
}

// Hidden-edge dashes on the screen (mitcad#2477, GitHub #695): the pen
// widened to a pixel kept its pattern in widths of the pen's own width, so
// that its dashes grew with it, the farther out the sheet was zoomed the
// longer (at 2 px/mm a 3 mm dash 8.3 mm long). Now each painted dash, its
// caps included, covers on the sheet what it covers on paper, at every
// zoom.
void sheetPenTests() {
  using mitcad::drawings::DrawingSheetView;
  const QJsonObject pens = penTable();
  // Zoomed in: the pen of the table, its pattern in its widths.
  const QPen own = DrawingSheetView::sheetPen(pens, QStringLiteral("hidden"), 50.0);
  CHECK(std::abs(own.widthF() - 0.18) < 1e-12);
  CHECK(own.style() == Qt::CustomDashLine);
  CHECK(own.capStyle() == Qt::RoundCap);
  CHECK(own.dashPattern().size() == 2);
  if (own.dashPattern().size() == 2) {
    CHECK(std::abs(own.dashPattern()[0] * 0.18 - 3.0) < 1e-9);
    CHECK(std::abs(own.dashPattern()[1] * 0.18 - 1.0) < 1e-9);
  }
  // On paper: 3 mm dashes 4 mm apart, 0.09 mm of cap at each end.
  const QVector<QPointF> paper = paintedDashes(own, 40.0);
  CHECK(paper.size() == 10);
  if (!paper.isEmpty()) {
    CHECK(std::abs(paper.first().x() + 0.09) < 1e-9 && std::abs(paper.first().y() - 3.09) < 1e-9);
  }
  // Out to where the one-pixel minimum applies, and farther: wider, the
  // same stretches painted.
  for (const double zoom : {5.0, 3.0, 2.0, 1.0, 0.5}) {
    const QPen pen = DrawingSheetView::sheetPen(pens, QStringLiteral("hidden"), zoom);
    CHECK(std::abs(pen.widthF() - std::max(0.18, 1.0 / zoom)) < 1e-12);
    CHECK(pen.capStyle() == Qt::RoundCap);
    if (!sameDashes(paintedDashes(pen, 40.0), paper, 1e-9)) {
      std::fprintf(stderr, "drawing_sheet_view.cpp: hidden dashes at %g px/mm not those on paper\n", zoom);
      ++failures;
    }
  }
  // A chain line at 0.5 px/mm (2 mm wide): its long dashes kept, its
  // 0.5 mm dot, shorter than the widening, a dot at the same middle; the
  // period (15.5 mm) kept.
  const QPen chainOwn = DrawingSheetView::sheetPen(pens, QStringLiteral("chain"), 50.0);
  const QPen chain = DrawingSheetView::sheetPen(pens, QStringLiteral("chain"), 0.5);
  const QVector<QPointF> chainPaper = paintedDashes(chainOwn, 60.0);
  const QVector<QPointF> chainScreen = paintedDashes(chain, 60.0);
  CHECK(chainPaper.size() == chainScreen.size());
  for (int i = 0; i < std::min(chainPaper.size(), chainScreen.size()); ++i) {
    const QPointF a = chainPaper[i];
    const QPointF b = chainScreen[i];
    if (a.y() - a.x() > 2.0) { // a long dash: the same stretch
      CHECK(std::abs(a.x() - b.x()) < 1e-6 && std::abs(a.y() - b.y()) < 1e-6);
    } else { // the dot: the same middle, the pen's width across
      CHECK(std::abs((a.x() + a.y()) - (b.x() + b.y())) < 1e-6);
      CHECK(std::abs((b.y() - b.x()) - 2.0) < 1e-3);
    }
  }
  // A continuous pen: only wider.
  const QPen thick = DrawingSheetView::sheetPen(pens, QStringLiteral("thick"), 1.0);
  CHECK(thick.style() == Qt::SolidLine && std::abs(thick.widthF() - 1.0) < 1e-12);

  // Painted: a hidden edge 39.5 mm long at 3 and 2 px/mm (where the pixel
  // minimum applies) shows its 10 dashes, each's middle within 1.5 px of
  // where it is on paper (1.5 mm + 4 mm steps from the line's start). It
  // ends in the middle of a gap: Qt's one-pixel lines paint the pixel that
  // holds their end point, and a line exactly 10 periods long (40 mm) had
  // the next dash start inside that pixel (0.08 mm past the end at 3 px/mm,
  // 0.16 mm at 2), painted as an 11th dash one pixel long.
  for (const double zoom : {3.0, 2.0}) {
    const QPen pen = DrawingSheetView::sheetPen(pens, QStringLiteral("hidden"), zoom);
    QImage image(static_cast<int>(std::ceil(50.0 * zoom)), 20, QImage::Format_RGB32);
    image.fill(Qt::white);
    {
      QPainter painter(&image);
      painter.translate(5.0 * zoom, 10.5);
      painter.scale(zoom, -zoom);
      painter.setPen(pen);
      painter.drawLine(QPointF(0.0, 0.0), QPointF(39.5, 0.0));
    }
    // The row the line is painted on: the one with the most ink.
    int row = 0;
    int most = -1;
    for (int y = 0; y < image.height(); ++y) {
      int ink = 0;
      for (int x = 0; x < image.width(); ++x) {
        ink += qGray(image.pixel(x, y)) < 160 ? 1 : 0;
      }
      if (ink > most) {
        most = ink;
        row = y;
      }
    }
    const QVector<QPoint> runs = inkRuns(image, row);
    CHECK(runs.size() == 10);
    if (runs.size() != 10) {
      std::fprintf(stderr, "drawing_sheet_view.cpp: %d dashes painted at %g px/mm, 10 expected\n",
                   static_cast<int>(runs.size()), zoom);
      // Where they are (pixels; the line from 5 mm to 44.5 mm), and the pen.
      for (const QPoint& run : runs) {
        std::fprintf(stderr, "drawing_sheet_view.cpp:   run %d..%d px (%.3f..%.3f mm from the line's start)\n",
                     run.x(), run.y(), run.x() / zoom - 5.0, (run.y() + 1) / zoom - 5.0);
      }
      QString dashes;
      for (const qreal d : pen.dashPattern()) {
        dashes += QStringLiteral(" %1").arg(d * pen.widthF(), 0, 'f', 4);
      }
      std::fprintf(stderr, "drawing_sheet_view.cpp:   pen %.4f mm, dashes (mm)%s, offset %.4f mm, row %d\n",
                   pen.widthF(), qPrintable(dashes), pen.dashOffset() * pen.widthF(), row);
      continue;
    }
    for (int i = 0; i < 10; ++i) {
      const double middle = (runs[i].x() + runs[i].y() + 1) / 2.0;
      const double expected = (5.0 + 1.5 + 4.0 * i) * zoom;
      CHECK(std::abs(middle - expected) <= 1.5);
    }
  }
}

// A balloon (annotation 2) on the sheet of sheetOf: its circle about
// (200, 120) with its number 1 in it, its leader from the circle to its
// anchor (150, 100) on the view, its arrowhead there; moved by `by`.
QJsonObject balloonGroup(const QPointF& by) {
  const QPointF centre = QPointF(200.0, 120.0) + by;
  const QPointF anchor(150.0, 100.0);
  QJsonArray items;
  items.append(QJsonObject{{QStringLiteral("line"), QJsonArray{xy(centre.x() - 5.0, centre.y() - 2.0),
                                                               xy(anchor.x(), anchor.y())}}});
  items.append(QJsonObject{{QStringLiteral("arc"), QJsonObject{{QStringLiteral("center"), xy(centre.x(), centre.y())},
                                                              {QStringLiteral("radius"), 5.0},
                                                              {QStringLiteral("start"), 0.0},
                                                              {QStringLiteral("end"), 6.283185307179586}}}});
  items.append(QJsonObject{{QStringLiteral("fill"), QJsonArray{xy(anchor.x(), anchor.y()),
                                                               xy(anchor.x() + 3.0, anchor.y() + 0.5),
                                                               xy(anchor.x() + 2.5, anchor.y() + 1.5)}}});
  items.append(QJsonObject{{QStringLiteral("text"), QStringLiteral("1")},
                           {QStringLiteral("at"), xy(centre.x(), centre.y() - 1.75)},
                           {QStringLiteral("height"), 3.5},
                           {QStringLiteral("angle"), 0.0},
                           {QStringLiteral("anchor"), QStringLiteral("middle")}});
  return {{QStringLiteral("id"), QStringLiteral("A2")}, {QStringLiteral("items"), items}};
}

// A dragged balloon (mitcad#4659): Esc with no drag is the tool's (during
// one: drawing_balloon_drag.cpp); a drag dropped moves it once; a drag on
// its arrowhead slides its tip instead.
void balloonDragTests() {
  using mitcad::drawings::DrawingSheetView;
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  QJsonObject drawn = sheetOf(297.0, 210.0);
  QJsonArray groups = drawn.value(QStringLiteral("groups")).toArray();
  groups.append(balloonGroup(QPointF()));
  drawn.insert(QStringLiteral("groups"), groups);
  drawn.insert(QStringLiteral("annotations"),
               QJsonArray{QJsonObject{{QStringLiteral("id"), 2},
                                      {QStringLiteral("view"), 1},
                                      {QStringLiteral("type"), QStringLiteral("balloon")},
                                      {QStringLiteral("label"), QStringLiteral("1")},
                                      {QStringLiteral("box"), QJsonArray{xy(148.0, 98.0), xy(206.0, 126.0)}}}});
  sheet.setSheet(drawn);
  const mitcad::drawings::SheetAnnotation* balloon = sheet.annotation(2);
  CHECK(balloon != nullptr);
  if (balloon == nullptr) {
    return;
  }
  CHECK(!balloon->tip.isEmpty());
  int moved = 0;
  int slid = 0;
  int cancelled = 0;
  int toolEsc = 0;
  QPointF movedBy;
  QObject::connect(&sheet, &DrawingSheetView::annotationMoved, [&moved, &movedBy](int id, QPointF delta) {
    if (id == 2) {
      ++moved;
      movedBy = delta;
    }
  });
  QObject::connect(&sheet, &DrawingSheetView::annotationTipMoved, [&slid](int, QPointF) { ++slid; });
  QObject::connect(&sheet, &DrawingSheetView::dragCancelled, [&cancelled] { ++cancelled; });
  QObject::connect(&sheet, &DrawingSheetView::toolCancelled, [&toolEsc] { ++toolEsc; });
  const QPointF on = sheet.toWidget(balloon->handle);
  const QPointF to = on + QPointF(40.0, 30.0);
  const QPointF by = sheet.toSheet(to) - sheet.toSheet(on);
  const auto escape = [&sheet] {
    QKeyEvent press(QEvent::KeyPress, Qt::Key_Escape, Qt::NoModifier);
    QApplication::sendEvent(&sheet, &press);
    QKeyEvent release(QEvent::KeyRelease, Qt::Key_Escape, Qt::NoModifier);
    QApplication::sendEvent(&sheet, &release);
  };

  // Esc with no drag under way is the workspace's as before.
  escape();
  CHECK(cancelled == 0);
  CHECK(toolEsc == 1);

  // Dragged and dropped: moved once, by the drag.
  mouse(sheet, QEvent::MouseButtonPress, on, Qt::LeftButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseMove, to, Qt::NoButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseButtonRelease, to, Qt::LeftButton, Qt::NoButton);
  CHECK(moved == 1);
  CHECK(same(movedBy, by));
  CHECK(slid == 0);

  // On its arrowhead: its tip slides, the balloon does not move.
  QPointF tip;
  for (const QPointF& p : balloon->tip) {
    tip += p / static_cast<double>(balloon->tip.size());
  }
  const QPointF tipAt = sheet.toWidget(tip);
  mouse(sheet, QEvent::MouseButtonPress, tipAt, Qt::LeftButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseMove, tipAt + QPointF(0.0, -20.0), Qt::NoButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseButtonRelease, tipAt + QPointF(0.0, -20.0), Qt::LeftButton, Qt::NoButton);
  CHECK(slid == 1);
  CHECK(moved == 1);
}

// A text's block and a table's cells are picked anywhere in them
// (mitcad#7454), after what another annotation draws there: not between a
// split table's blocks, not in the box of a table's tags or of a note's
// leader (mitcad#717), and not by a tool.
void blockPickTests() {
  using mitcad::drawings::DrawingSheetView;
  using mitcad::drawings::SheetPick;
  const auto textItem = [](double x, double y, double width) {
    return QJsonObject{{QStringLiteral("text"), QStringLiteral("AAA")},
                       {QStringLiteral("at"), xy(x, y)},
                       {QStringLiteral("height"), 5.0},
                       {QStringLiteral("width"), width},
                       {QStringLiteral("angle"), 0.0},
                       {QStringLiteral("anchor"), QStringLiteral("start")}};
  };
  const auto lineItem = [](double x1, double y1, double x2, double y2) {
    return QJsonObject{{QStringLiteral("line"), QJsonArray{xy(x1, y1), xy(x2, y2)}}};
  };
  QJsonObject drawn = sheetOf(297.0, 210.0);
  QJsonArray groups = drawn.value(QStringLiteral("groups")).toArray();
  QJsonArray annotations;
  const auto add = [&groups, &annotations](int id, const char* type, const QRectF& box, const QJsonArray& items,
                                           const QJsonObject& grid = QJsonObject()) {
    groups.append(QJsonObject{{QStringLiteral("id"), QStringLiteral("A%1").arg(id)}, {QStringLiteral("items"), items}});
    annotations.append(QJsonObject{{QStringLiteral("id"), id},
                                   {QStringLiteral("view"), 1},
                                   {QStringLiteral("type"), QString::fromLatin1(type)},
                                   {QStringLiteral("box"),
                                    QJsonArray{xy(box.left(), box.top()), xy(box.right(), box.bottom())}},
                                   {QStringLiteral("grid"), grid}});
  };
  // A text of a long line and a short one under it.
  add(2, "text", QRectF(150.0, 172.0, 60.0, 13.0), {textItem(150.0, 180.0, 60.0), textItem(150.0, 172.0, 15.0)});
  // A hole table in two blocks with 20 mm between them, its tag on the view.
  const auto block = [](double left) {
    return QJsonObject{{QStringLiteral("x"), QJsonArray{left, left + 20.0, left + 50.0}},
                       {QStringLiteral("top"), 140.0},
                       {QStringLiteral("bottom"), 110.0}};
  };
  QJsonObject grid = block(150.0);
  grid.insert(QStringLiteral("blocks"), QJsonArray{block(150.0), block(220.0)});
  QJsonArray cells{textItem(30.0, 40.0, 5.0)};
  for (const double left : {150.0, 220.0}) {
    for (const double x : {left, left + 20.0, left + 50.0}) {
      cells.append(lineItem(x, 110.0, x, 140.0));
    }
    cells.append(lineItem(left, 110.0, left + 50.0, 110.0));
    cells.append(lineItem(left, 140.0, left + 50.0, 140.0));
  }
  add(3, "hole_table", QRectF(30.0, 40.0, 240.0, 100.0), cells, grid);
  // A dimension over a cell of the hole table and one of the custom table.
  add(4, "linear", QRectF(40.0, 75.0, 215.0, 75.0),
      {lineItem(255.0, 100.0, 255.0, 150.0), lineItem(40.0, 75.0, 40.0, 115.0)});
  // A note of two lines on a leader from the view.
  add(5, "note", QRectF(100.0, 50.0, 95.0, 36.0),
      {lineItem(100.0, 50.0, 150.0, 80.0), textItem(155.0, 81.0, 40.0), textItem(155.0, 73.0, 12.0)});
  add(6, "custom_table", QRectF(20.0, 80.0, 70.0, 30.0), {lineItem(20.0, 80.0, 90.0, 80.0)});
  drawn.insert(QStringLiteral("groups"), groups);
  drawn.insert(QStringLiteral("annotations"), annotations);

  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet(drawn);
  const QPointF besideShort(190.0, 174.0);
  const QPointF emptyCell(185.0, 125.0);
  const QPointF betweenBlocks(210.0, 125.0);
  CHECK(sheet.annotationAt(besideShort) == 2);
  CHECK(sheet.annotationAt(emptyCell) == 3);
  CHECK(sheet.annotationAt(QPointF(245.0, 125.0)) == 3);
  CHECK(sheet.annotationAt(betweenBlocks) == 0);
  CHECK(sheet.annotationAt(QPointF(60.0, 55.0)) == 0);
  CHECK(sheet.annotationAt(QPointF(180.0, 75.0)) == 5);
  CHECK(sheet.annotationAt(QPointF(120.0, 78.0)) == 0);
  CHECK(sheet.annotationAt(QPointF(125.0, 65.0)) == 5);
  CHECK(sheet.annotationAt(QPointF(65.0, 95.0)) == 6);
  // The dimension's own line before the tables' cells under it.
  CHECK(sheet.annotationAt(QPointF(255.5, 125.0)) == 4);
  CHECK(sheet.annotationAt(QPointF(40.5, 95.0)) == 4);
  // A tool that picks an annotation takes what it took before.
  sheet.setPick(SheetPick::Annotation);
  CHECK(sheet.annotationAt(besideShort) == 0);
  CHECK(sheet.annotationAt(emptyCell) == 0);
  CHECK(sheet.annotationAt(QPointF(40.5, 95.0)) == 6);
  sheet.setPick(SheetPick::None);

  // A drag from there moves it; one from between the blocks selects by a
  // box and moves nothing.
  QList<int> moved;
  QObject::connect(&sheet, &DrawingSheetView::annotationMoved, [&moved](int id, QPointF) { moved << id; });
  const auto drag = [&sheet](const QPointF& from) {
    const QPointF on = sheet.toWidget(from);
    const QPointF to = on + QPointF(12.0, 10.0);
    mouse(sheet, QEvent::MouseButtonPress, on, Qt::LeftButton, Qt::LeftButton);
    mouse(sheet, QEvent::MouseMove, to, Qt::NoButton, Qt::LeftButton);
    mouse(sheet, QEvent::MouseButtonRelease, to, Qt::LeftButton, Qt::NoButton);
  };
  drag(besideShort);
  CHECK(sheet.selectedAnnotation() == 2);
  drag(emptyCell);
  CHECK(sheet.selectedAnnotation() == 3);
  drag(betweenBlocks);
  CHECK(sheet.selectedAnnotation() == 0);
  CHECK((moved == QList<int>{2, 3}));
}

// A page of the Notebook in its frame (mitcad#8137): picked anywhere in it,
// resized by its right and lower edge and their corner while it is selected
// alone, its upper left corner kept, else moved; and its place told as one
// kept out of agents' pictures.
void pageFrameTests() {
  using mitcad::drawings::DrawingSheetView;
  QJsonObject drawn = sheetOf(297.0, 210.0);
  drawn.insert(QStringLiteral("annotations"),
               QJsonArray{QJsonObject{{QStringLiteral("id"), 7},
                                      {QStringLiteral("type"), QStringLiteral("notebook_page")},
                                      {QStringLiteral("overflows"), true},
                                      {QStringLiteral("warning"), QStringLiteral("it does not fit its frame")},
                                      {QStringLiteral("box"), QJsonArray{xy(150.0, 60.0), xy(240.0, 120.0)}}}});
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet(drawn);
  int moved = 0;
  QVector<QSizeF> sizes;
  QObject::connect(&sheet, &DrawingSheetView::annotationMoved, [&moved](int, QPointF) { ++moved; });
  QObject::connect(&sheet, &DrawingSheetView::pageFrameDragged, [&sizes](int id, QSizeF size) {
    CHECK(id == 7);
    sizes.append(size);
  });
  const auto drag = [&sheet](const QPointF& from, const QPointF& to) {
    mouse(sheet, QEvent::MouseButtonPress, sheet.toWidget(from), Qt::LeftButton, Qt::LeftButton);
    mouse(sheet, QEvent::MouseMove, sheet.toWidget(to), Qt::NoButton, Qt::LeftButton);
    mouse(sheet, QEvent::MouseButtonRelease, sheet.toWidget(to), Qt::LeftButton, Qt::NoButton);
  };
  const auto sized = [&sizes](double width, double height) {
    return !sizes.isEmpty() && std::abs(sizes.last().width() - width) < 0.5 &&
           std::abs(sizes.last().height() - height) < 0.5;
  };
  // Its middle selects and moves it; an edge resizes it only from then on.
  CHECK(sheet.annotationAt(QPointF(195.0, 90.0)) == 7);
  drag(QPointF(195.0, 90.0), QPointF(205.0, 95.0));
  CHECK(sheet.selectedAnnotation() == 7 && moved == 1 && sizes.isEmpty());
  drag(QPointF(240.0, 90.0), QPointF(260.0, 100.0));
  CHECK(sizes.size() == 1 && sized(110.0, 60.0));
  drag(QPointF(195.0, 60.0), QPointF(205.0, 40.0));
  CHECK(sizes.size() == 2 && sized(90.0, 80.0));
  drag(QPointF(240.0, 60.0), QPointF(230.0, 50.0));
  CHECK(sizes.size() == 3 && sized(80.0, 70.0));
  // Never smaller than a frame may be.
  drag(QPointF(240.0, 60.0), QPointF(100.0, 200.0));
  CHECK(sizes.size() == 4 && sized(10.0, 10.0));
  CHECK(moved == 1);

  // Painted, its mark on the paper only as an overlay, and its area told.
  CHECK(!sheet.grab().isNull());
  const QVariantList areas = sheet.property("mitcadPrivateAreas").toList();
  CHECK(areas.size() == 1 && areas.first().toRect().contains(sheet.toWidget(QPointF(151.0, 61.0)).toPoint()) &&
        areas.first().toRect().contains(sheet.toWidget(QPointF(239.0, 119.0)).toPoint()));
}

} // namespace

int drawingSheetViewTests() {
  using mitcad::drawings::DrawingSheetView;
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet(sheetOf(297.0, 210.0));
  const QPointF probe(100.0, 100.0);
  const QPointF fitted = sheet.toWidget(probe);

  // A wheel zoom, then the model's next answer of the same size: the zoom
  // stays (mitcad#751).
  wheel(sheet, QPointF(400.0, 300.0), 2);
  const QPointF zoomed = sheet.toWidget(probe);
  CHECK(!same(zoomed, fitted));
  sheet.setSheet(sheetOf(297.0, 210.0));
  CHECK(same(sheet.toWidget(probe), zoomed));
  // A pan with the middle button, kept too.
  mouse(sheet, QEvent::MouseButtonPress, QPointF(300.0, 300.0), Qt::MiddleButton, Qt::MiddleButton);
  mouse(sheet, QEvent::MouseMove, QPointF(340.0, 320.0), Qt::NoButton, Qt::MiddleButton);
  mouse(sheet, QEvent::MouseButtonRelease, QPointF(340.0, 320.0), Qt::MiddleButton, Qt::NoButton);
  const QPointF panned = sheet.toWidget(probe);
  CHECK(same(panned, zoomed + QPointF(40.0, 20.0)));
  sheet.setSheet(sheetOf(297.0, 210.0));
  CHECK(same(sheet.toWidget(probe), panned));
  // Another size: the whole sheet again.
  sheet.setSheet(sheetOf(420.0, 297.0));
  const QPointF larger = sheet.toWidget(probe);
  CHECK(!same(larger, panned));
  sheet.fit();
  CHECK(same(sheet.toWidget(probe), larger));

  // The sheet painted once into its picture; moves of the pointer over it
  // (the view under it changing) paint over the picture without painting
  // the sheet again (mitcad#759).
  const QPixmap first = sheet.grab();
  CHECK(!first.isNull());
  const int painted = sheet.sheetPaints();
  CHECK(painted >= 1);
  // The filled square is on the picture, the paper white beside it.
  const QImage firstImage = first.toImage();
  CHECK(qGray(firstImage.pixel(sheet.toWidget(QPointF(55.0, 40.0)).toPoint())) < 64);
  CHECK(qGray(firstImage.pixel(sheet.toWidget(QPointF(200.0, 150.0)).toPoint())) > 192);
  for (const QPointF& at : {QPointF(10.0, 10.0), sheet.toWidget(QPointF(90.0, 35.0)), QPointF(15.0, 20.0)}) {
    mouse(sheet, QEvent::MouseMove, at, Qt::NoButton, Qt::NoButton);
    const QPixmap hovered = sheet.grab();
    CHECK(!hovered.isNull());
  }
  CHECK(sheet.sheetPaints() == painted);
  // A zoom by the wheel and a pan with the middle button show the picture
  // moved and scaled, without painting the sheet again (mitcad#3390)...
  wheel(sheet, QPointF(400.0, 300.0), -1);
  const QPixmap after = sheet.grab();
  CHECK(!after.isNull());
  CHECK(sheet.sheetPaints() == painted);
  mouse(sheet, QEvent::MouseButtonPress, QPointF(300.0, 300.0), Qt::MiddleButton, Qt::MiddleButton);
  for (int step = 1; step <= 4; ++step) {
    mouse(sheet, QEvent::MouseMove, QPointF(300.0 + 10.0 * step, 300.0 + 5.0 * step), Qt::NoButton,
          Qt::MiddleButton);
    CHECK(!sheet.grab().isNull());
  }
  mouse(sheet, QEvent::MouseButtonRelease, QPointF(340.0, 320.0), Qt::MiddleButton, Qt::NoButton);
  CHECK(sheet.sheetPaints() == painted);
  CHECK(sheet.motionSteps() == 5);
  // ...where the sheet is now: the square dark, the paper white beside it.
  const QImage moved = sheet.grab().toImage();
  CHECK(qGray(moved.pixel(sheet.toWidget(QPointF(55.0, 40.0)).toPoint())) < 64);
  CHECK(qGray(moved.pixel(sheet.toWidget(QPointF(200.0, 150.0)).toPoint())) > 192);
  // Shown (grabbed) until the sheet was painted again since `before`.
  const auto paintedSince = [&sheet](int before) {
    return [&sheet, before] {
      const QPixmap shown = sheet.grab();
      return !shown.isNull() && sheet.sheetPaints() > before;
    };
  };
  // The motion ended: painted again once, at its own place, as the moved
  // picture showed it (the zoom of a notch blurs the lines a little).
  CHECK(waitUntil(paintedSince(painted)));
  CHECK(sheet.sheetPaints() == painted + 1);
  CHECK(sheet.motionSteps() == 0);
  const QImage settled = sheet.grab().toImage();
  CHECK(sheet.sheetPaints() == painted + 1);
  CHECK(qGray(settled.pixel(sheet.toWidget(QPointF(55.0, 40.0)).toPoint())) < 64);
  CHECK(qGray(settled.pixel(sheet.toWidget(QPointF(200.0, 150.0)).toPoint())) > 192);
  CHECK(differentPixels(moved, settled, 96) < moved.width() * moved.height() / 200);
  // A pan alone by whole pixels shows exactly what painting the sheet
  // there gives.
  const int beforePan = sheet.sheetPaints();
  mouse(sheet, QEvent::MouseButtonPress, QPointF(300.0, 300.0), Qt::MiddleButton, Qt::MiddleButton);
  mouse(sheet, QEvent::MouseMove, QPointF(330.0, 280.0), Qt::NoButton, Qt::MiddleButton);
  mouse(sheet, QEvent::MouseButtonRelease, QPointF(330.0, 280.0), Qt::MiddleButton, Qt::NoButton);
  const QImage pannedPicture = sheet.grab().toImage();
  CHECK(sheet.sheetPaints() == beforePan);
  CHECK(waitUntil(paintedSince(beforePan)));
  CHECK(differentPixels(pannedPicture, sheet.grab().toImage(), 8) == 0);
  // A zoom past twice the picture's paints it again at once, for the
  // zoom's resolution; a pan that brings what the picture lacks into sight
  // too.
  const int beforeZoom = sheet.sheetPaints();
  wheel(sheet, QPointF(400.0, 300.0), 6); // 1.15^6: 2.3 times
  CHECK(!sheet.grab().isNull());
  CHECK(sheet.sheetPaints() == beforeZoom + 1);
  mouse(sheet, QEvent::MouseButtonPress, QPointF(700.0, 500.0), Qt::MiddleButton, Qt::MiddleButton);
  mouse(sheet, QEvent::MouseMove, QPointF(100.0, 100.0), Qt::NoButton, Qt::MiddleButton);
  CHECK(!sheet.grab().isNull());
  CHECK(sheet.sheetPaints() == beforeZoom + 2);
  mouse(sheet, QEvent::MouseButtonRelease, QPointF(100.0, 100.0), Qt::MiddleButton, Qt::NoButton);
  // A new sheet of the same size (a view edited) paints it again.
  const int beforeEdit = sheet.sheetPaints();
  sheet.setSheet(sheetOf(420.0, 297.0));
  CHECK(!sheet.grab().isNull());
  CHECK(sheet.sheetPaints() == beforeEdit + 1);
  sheet.fit();

  // Corner dots (mitcad#1338): a filled dot at each corner given, on the
  // screen only, gone when they are cleared; the corner under the pointer
  // a filled marker.
  sheet.fit();
  const QPointF corner(200.0, 150.0); // on the paper, away from the items
  const QPoint pixel = sheet.toWidget(corner).toPoint();
  const auto grey = [&sheet, pixel] { return qGray(sheet.grab().toImage().pixel(pixel)); };
  CHECK(grey() > 192);
  sheet.setCornerDots({corner}, 3.0);
  CHECK(sheet.cornerDotCount() == 1);
  CHECK(grey() < 192);
  sheet.setCornerDots({}, 3.0);
  CHECK(sheet.cornerDotCount() == 0);
  CHECK(grey() > 192);
  QJsonArray hovered;
  hovered.append(QJsonObject{{QStringLiteral("point"), xy(corner.x(), corner.y())}});
  sheet.setHoverMarks(hovered);
  CHECK(grey() < 192);
  sheet.setHoverMarks(QJsonArray());
  CHECK(grey() > 192);

  // The marks of a line hovered and picked (mitcad#1618): as wide as the
  // line is drawn at the zoom (its pen's width, here 0.7 mm)
  // and 2 pixels more on each side, fitted and zoomed in; without a pen,
  // the fixed widths.
  {
    QJsonObject withPens = sheetOf(420.0, 297.0);
    withPens.insert(QStringLiteral("pens"),
                    QJsonObject{{QStringLiteral("thick"), QJsonObject{{QStringLiteral("width"), 0.7}}}});
    sheet.setSheet(withPens);
    sheet.fit();
    QJsonArray edge;
    edge.append(xy(20.0, 20.0));
    edge.append(xy(120.0, 20.0));
    const QJsonObject marked{{QStringLiteral("line"), edge}, {QStringLiteral("pen"), QStringLiteral("thick")}};
    const QJsonObject bare{{QStringLiteral("line"), edge}};
    const auto expected = [&sheet] {
      return std::max(0.7 * sheet.zoom(), 1.0) + 2.0 * DrawingSheetView::kMarkMargin;
    };
    const double fittedZoom = sheet.zoom();
    CHECK(std::abs(sheet.markWidth(marked, false) - std::max(expected(), DrawingSheetView::kHoverMarkWidth)) < 1e-9);
    CHECK(std::abs(sheet.markWidth(marked, true) - std::max(expected(), DrawingSheetView::kPickMarkWidth)) < 1e-9);
    CHECK(sheet.markWidth(bare, false) == DrawingSheetView::kHoverMarkWidth);
    CHECK(sheet.markWidth(bare, true) == DrawingSheetView::kPickMarkWidth);
    // Zoomed in about the edge's middle: wider with the line.
    const QPointF middle(70.0, 20.0);
    wheel(sheet, sheet.toWidget(middle), 16);
    CHECK(sheet.zoom() > 4.0 * fittedZoom);
    const double drawn = 0.7 * sheet.zoom();
    CHECK(drawn > 8.0);
    CHECK(std::abs(sheet.markWidth(marked, false) - (drawn + 4.0)) < 1e-9);
    CHECK(std::abs(sheet.markWidth(marked, true) - (drawn + 4.0)) < 1e-9);
    CHECK(sheet.markWidth(bare, true) == DrawingSheetView::kPickMarkWidth);
    // On the screen, the pixel whose centre lies midway between the drawn
    // line's edge and the mark's (1 pixel from each): the paper without
    // the mark, the hover's magenta (mitcad#3270: red and blue well over
    // green) or the pick's orange with it; the line
    // itself still dark under the mark.
    const QPointF centre = sheet.toWidget(middle);
    const QPoint beside(static_cast<int>(std::floor(centre.x())),
                        static_cast<int>(std::floor(centre.y() + drawn / 2.0 + 1.0)));
    const QPoint onLine(static_cast<int>(std::floor(centre.x())), static_cast<int>(std::floor(centre.y())));
    const auto colourAt = [&sheet](const QPoint& at) { return QColor(sheet.grab().toImage().pixel(at)); };
    CHECK(qGray(colourAt(beside).rgb()) > 192);
    CHECK(qGray(colourAt(onLine).rgb()) < 64);
    QJsonArray markedItems;
    markedItems.append(marked);
    sheet.setHoverMarks(markedItems);
    const QColor hoveredBeside = colourAt(beside);
    CHECK(std::min(hoveredBeside.red(), hoveredBeside.blue()) > hoveredBeside.green() + 40);
    CHECK(qGray(colourAt(onLine).rgb()) < 128);
    sheet.setHoverMarks(QJsonArray());
    sheet.setPickMarks(markedItems);
    const QColor pickedBeside = colourAt(beside);
    CHECK(pickedBeside.red() > pickedBeside.blue() + 40);
    CHECK(qGray(colourAt(onLine).rgb()) < 128);
    sheet.setPickMarks(QJsonArray());
    CHECK(qGray(colourAt(beside).rgb()) > 192);
    // What Re-attach has not confirmed yet (mitcad#7753) is in the hover's
    // color all along the line, the one asked wider; a pick made on the
    // same line stays orange, the asked one's color showing round it.
    const auto isViolet = [](const QColor& c) { return std::min(c.red(), c.blue()) > c.green() + 40; };
    const auto isOrange = [](const QColor& c) { return c.red() > c.blue() + 40 && c.green() > c.blue() + 10; };
    const auto isPaper = [](const QColor& c) { return qGray(c.rgb()) > 240; };
    const auto pendingOf = [](QJsonObject item, bool asked) {
      item.insert(QStringLiteral("pending"), true);
      if (asked) {
        item.insert(QStringLiteral("asked"), true);
      }
      return item;
    };
    // Midway in the band by which only the asked one's mark is wider.
    const double wider = DrawingSheetView::kMarkMargin + DrawingSheetView::kAskedMarkMargin / 2.0;
    const QPoint farther(beside.x(), static_cast<int>(std::floor(centre.y() + drawn / 2.0 + wider)));
    sheet.setPickMarks(QJsonArray{pendingOf(marked, false)});
    {
      const QImage image = sheet.grab().toImage();
      const int reach = static_cast<int>(3.0 * (drawn + 4.0));
      bool whole = true;
      for (int x = beside.x() - reach; x <= beside.x() + reach; ++x) {
        whole = whole && isViolet(QColor(image.pixel(x, beside.y())));
      }
      CHECK(whole);
    }
    CHECK(isPaper(colourAt(farther)));
    sheet.setPickMarks(QJsonArray{pendingOf(marked, true)});
    CHECK(isViolet(colourAt(beside)));
    CHECK(isViolet(colourAt(farther)));
    // Listed first, painted last.
    sheet.setPickMarks(QJsonArray{marked, pendingOf(marked, true)});
    CHECK(isOrange(colourAt(beside)));
    CHECK(isViolet(colourAt(farther)));
    // The hover comes and goes over it.
    sheet.setPickMarks(QJsonArray{pendingOf(marked, false)});
    sheet.setHoverMarks(markedItems);
    sheet.setHoverMarks(QJsonArray());
    CHECK(isViolet(colourAt(beside)));
    // A point beside the line, on the paper: filled, the asked one larger.
    const QPoint cornerAt = beside + QPoint(0, 40);
    const QPointF cornerOn = sheet.toSheet(QPointF(cornerAt) + QPointF(0.5, 0.5));
    const QJsonObject cornerItem{{QStringLiteral("point"), xy(cornerOn.x(), cornerOn.y())}};
    const QPoint rim = cornerAt + QPoint(static_cast<int>(DrawingSheetView::kCornerMarkerRadius) + 1, 0);
    sheet.setPickMarks(QJsonArray{pendingOf(cornerItem, false)});
    CHECK(isViolet(colourAt(cornerAt)));
    CHECK(!isViolet(colourAt(rim)));
    sheet.setPickMarks(QJsonArray{pendingOf(cornerItem, true)});
    CHECK(isViolet(colourAt(cornerAt)));
    CHECK(isViolet(colourAt(rim)));
    sheet.setPickMarks(QJsonArray{cornerItem});
    CHECK(isOrange(colourAt(cornerAt)));
    sheet.setPickMarks(QJsonArray());
    sheet.fit();
  }

  // A circle seen tilted (mitcad#6148) is marked along the points of its
  // ellipse, closed for a whole circle and open for an arc, hovered and
  // picked; nothing is painted across it or over the arc's missing part.
  {
    const QPointF left(180.0, 150.0);
    const QPointF top(200.0, 160.0);
    const QPointF right(220.0, 150.0);
    const QPointF bottom(200.0, 140.0);
    const auto marksOf = [](const QVector<QPointF>& corners, bool closed) {
      QJsonArray points;
      for (const QPointF& p : corners) {
        points.append(xy(p.x(), p.y()));
      }
      QJsonArray items;
      items.append(QJsonObject{{QStringLiteral("polyline"), points}, {QStringLiteral("closed"), closed}});
      return items;
    };
    const auto greyAt = [&sheet](const QPointF& at) {
      return qGray(sheet.grab().toImage().pixel(sheet.toWidget(at).toPoint()));
    };
    const QVector<QPointF> sides{(left + top) / 2.0, (top + right) / 2.0, (right + bottom) / 2.0};
    const QPointF last = (bottom + left) / 2.0;
    const QPointF inside(200.0, 150.0);
    for (const bool picked : {false, true}) {
      const auto show = [&sheet, picked](const QJsonArray& items) {
        if (picked) {
          sheet.setPickMarks(items);
        } else {
          sheet.setHoverMarks(items);
        }
      };
      const int paper = greyAt(last);
      show(marksOf({left, top, right, bottom}, true));
      for (const QPointF& side : sides) {
        CHECK(greyAt(side) < paper - 20);
      }
      CHECK(greyAt(last) < paper - 20);
      CHECK(greyAt(inside) == paper);
      show(marksOf({left, top, right, bottom}, false));
      for (const QPointF& side : sides) {
        CHECK(greyAt(side) < paper - 20);
      }
      CHECK(greyAt(last) == paper);
      CHECK(greyAt(inside) == paper);
      show(QJsonArray());
      CHECK(greyAt(sides.first()) == paper);
    }
  }

  // A section's line and a break's sides (mitcad#1362): each click snaps
  // to the point the model gives (here a hole's centre at (50, 35) and a
  // corner at (90, 37)), asked on the view of the first click; a section's
  // second near none of them turns onto a multiple of 45 degrees from its
  // first; Shift: as clicked.
  using mitcad::drawings::SheetPick;
  using mitcad::drawings::ToolPicks;
  QVector<ToolPicks> got;
  QObject::connect(&sheet, &DrawingSheetView::picked, &sheet, [&got](const ToolPicks& p) { got.append(p); });
  QVector<int> askedOn;
  sheet.setPointSnap([&askedOn](int on, const QPointF& at) -> std::optional<QPointF> {
    askedOn.append(on);
    for (const QPointF& p : {QPointF(50.0, 35.0), QPointF(90.0, 37.0)}) {
      if (std::hypot(at.x() - p.x(), at.y() - p.y()) < 1.0) {
        return p;
      }
    }
    return std::nullopt;
  });
  const auto click = [&sheet](const QPointF& at, Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
    const QPointF w = sheet.toWidget(at);
    mouse(sheet, QEvent::MouseButtonPress, w, Qt::LeftButton, Qt::LeftButton, modifiers);
    mouse(sheet, QEvent::MouseButtonRelease, w, Qt::LeftButton, Qt::NoButton, modifiers);
  };
  const QPointF nearCentre(50.4, 35.3);
  const QPointF placed(200.0, 150.0);
  sheet.setPick(SheetPick::Line, true);
  // Through the centre, its second click off the view, 1.9° off upright:
  // upright, as long as it was.
  click(nearCentre);
  click(QPointF(51.0, 65.0));
  CHECK(sheet.isPlacing());
  click(placed);
  CHECK(got.size() == 1);
  if (got.size() == 1) {
    const ToolPicks& line = got[0];
    CHECK(line.view == 1 && line.points.size() == 3);
    if (line.points.size() == 3) {
      CHECK(closeTo(line.points[0], QPointF(50.0, 35.0)));
      CHECK(closeTo(line.points[1], QPointF(50.0, 35.0 + std::hypot(1.0, 30.0))));
      CHECK(closeTo(line.points[2], placed));
    }
  }
  CHECK(askedOn.size() == 2 && askedOn.value(0) == 1 && askedOn.value(1) == 1);
  // Near 45°: 45°.
  click(nearCentre);
  click(QPointF(70.0, 56.0));
  click(placed);
  CHECK(got.size() == 2);
  if (got.size() == 2 && got[1].points.size() == 3) {
    const double r = std::hypot(20.0, 21.0) / std::sqrt(2.0);
    CHECK(closeTo(got[1].points[1], QPointF(50.0 + r, 35.0 + r)));
  }
  // The corner 3.3° off level: its point wins over the angle.
  click(nearCentre);
  click(QPointF(90.3, 37.3));
  click(placed);
  CHECK(got.size() == 3);
  if (got.size() == 3 && got[2].points.size() == 3) {
    CHECK(closeTo(got[2].points[1], QPointF(90.0, 37.0)));
  }
  // Shift held: where it is clicked, nothing asked.
  const qsizetype asked = askedOn.size();
  click(nearCentre, Qt::ShiftModifier);
  click(QPointF(51.0, 55.0), Qt::ShiftModifier);
  click(placed);
  CHECK(askedOn.size() == asked);
  CHECK(got.size() == 4);
  if (got.size() == 4 && got[3].points.size() == 3) {
    CHECK(closeTo(got[3].points[0], nearCentre));
    CHECK(closeTo(got[3].points[1], QPointF(51.0, 55.0)));
  }
  // A break: its sides snap to points, the second never turns.
  sheet.setPick(SheetPick::Line, false);
  click(nearCentre);
  click(QPointF(51.0, 55.0));
  CHECK(got.size() == 5);
  if (got.size() == 5 && got[4].points.size() == 2) {
    CHECK(closeTo(got[4].points[0], QPointF(50.0, 35.0)));
    CHECK(closeTo(got[4].points[1], QPointF(51.0, 55.0)));
  }
  sheet.setPick(SheetPick::None, false);

  sheetPenTests();
  centerMarkPaintTests();
  shadeTests();
  shadeLayerTests();
  balloonDragTests();
  blockPickTests();
  pageFrameTests();
  return failures;
}
MITCAD_UNIT_TEST(drawingSheetViewTests);
