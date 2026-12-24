// SPDX-License-Identifier: MIT
// The drafting view's tiles and the Model tab's drawing area (mitcad#4737):
// a tile read from the model's `drafting_view` answer, the tiles kept by
// chunk token (an answer with the tokens held brings only the changed
// ones; a chunk no longer shown drops its tile; a style change starts
// again), painted where their space lies; the drawing area asks for a
// window at a power-of-two pixel, asks nothing for a zoom within that
// power, and asks again with the tokens it holds after an edit; a model
// space background chosen (mitcad#5227) paints the tiles held again, the
// ink following it, without asking; a text run outside what is shown is
// not painted (mitcad#5321). Plain Qt
// Widgets on the offscreen platform, against a stand-in of the model.
#include "UnitTests.hpp"
#include "drawings/DraftingCanvas.hpp"
#include "drawings/DraftingTiles.hpp"

#include <QCoreApplication>
#include <QFont>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QPainter>
#include <QPalette>
#include <QPixmap>
#include <QRectF>
#include <QStringList>
#include <QTransform>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <optional>

namespace {

using mitcad::drawings::DraftingCanvas;
using mitcad::drawings::DraftingTiles;
using mitcad::drawings::DraftingViewKey;

// A list of one item, appended: MSVC takes QJsonArray{QJsonArray{...}} for a
// copy of the inner array (one element in braces), not a list holding it.
QJsonArray listOf(const QJsonValue& item) {
  QJsonArray list;
  list.append(item);
  return list;
}

QJsonObject lineTile(const QString& token, double x0, double y0, double x1, double y1) {
  const QJsonObject group{{QStringLiteral("lines"), listOf(QJsonArray{x0, y0, x1, y1})}};
  return QJsonObject{{QStringLiteral("token"), token},
                     {QStringLiteral("position"), 0},
                     {QStringLiteral("entities"), 1},
                     {QStringLiteral("groups"), QJsonArray{group}}};
}

QJsonObject answerOf(const QString& style, const QStringList& chunks, const QJsonArray& tiles) {
  return QJsonObject{{QStringLiteral("style"), style},
                     {QStringLiteral("chunks"), QJsonArray::fromStringList(chunks)},
                     {QStringLiteral("tiles"), tiles},
                     {QStringLiteral("extents"), QJsonObject{{QStringLiteral("min"), QJsonArray{0.0, 0.0}},
                                                            {QStringLiteral("max"), QJsonArray{100.0, 100.0}}}}};
}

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

// Whether a pixel within 2 of `at` is light (white ink on a dark
// background, mitcad#5227).
bool lightInked(const QImage& image, QPoint at) {
  for (int dy = -2; dy <= 2; ++dy) {
    for (int dx = -2; dx <= 2; ++dx) {
      const QPoint q = at + QPoint(dx, dy);
      if (image.rect().contains(q) && qGray(image.pixel(q)) > 200) {
        return true;
      }
    }
  }
  return false;
}

// A square 10 wide filled with a gradient of this kind and colors at angle
// 0, painted by the Model tab's tiles at 10 pixels a unit: its box 20 to 120
// pixels across and 50 to 150 down.
QImage paintedGradient(const QString& kind, const QString& first, const QString& last) {
  const QJsonObject gradient{{QStringLiteral("rings"), listOf(QJsonArray{0, 0, 10, 0, 10, 10, 0, 10})},
                             {QStringLiteral("kind"), kind},
                             {QStringLiteral("angle"), 0.0},
                             {QStringLiteral("shift"), 0.0},
                             {QStringLiteral("colors"), QJsonArray{first, last}}};
  const QJsonObject group{{QStringLiteral("gradients"), listOf(gradient)}};
  const QJsonObject tile{{QStringLiteral("token"), QStringLiteral("1")},
                         {QStringLiteral("entities"), 1},
                         {QStringLiteral("groups"), listOf(group)}};
  DraftingTiles tiles;
  DraftingViewKey key;
  key.space = QStringLiteral("model");
  key.window = QRectF(0.0, 0.0, 20.0, 20.0);
  key.pixel = 0.1;
  tiles.take(key, answerOf(QStringLiteral("s"), {QStringLiteral("1")}, listOf(tile)));
  QImage image(200, 200, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::white);
  QPainter painter(&image);
  tiles.paint(painter, QTransform(10.0, 0.0, 0.0, -10.0, 20.0, 150.0), 4.0, Qt::black, Qt::white);
  painter.end();
  return image;
}

// Whether a pixel's color is within 4 of red, green and blue (0 to 255).
bool nearColor(const QColor& color, double red, double green, double blue) {
  return std::abs(color.red() - red) <= 4.0 && std::abs(color.green() - green) <= 4.0 &&
         std::abs(color.blue() - blue) <= 4.0;
}

} // namespace

int draftingTilesTests() {
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "drafting_tiles: %s\n", message);
      ++failures;
    }
  };

  // A tile as the query gives it.
  {
    const QJsonObject group{{QStringLiteral("color"), QStringLiteral("#ff0000")},
                            {QStringLiteral("weight"), 0.5},
                            {QStringLiteral("lines"),
                             QJsonArray{QJsonArray{0, 0, 10, 0, 10, 10}, QJsonArray{1, 1, 2, 2}}},
                            {QStringLiteral("dots"), QJsonArray{5, 5, 6, 6}},
                            {QStringLiteral("fills"), listOf(listOf(QJsonArray{0, 0, 1, 0, 1, 1}))}};
    const auto tile = mitcad::drawings::parseDraftingTile(
        QJsonObject{{QStringLiteral("token"), QStringLiteral("7")},
                    {QStringLiteral("entities"), 3},
                    {QStringLiteral("groups"), QJsonArray{group, QJsonObject{}}}});
    check(tile.token == QStringLiteral("7") && tile.entities == 3 && tile.pens.size() == 2, "a tile's token and pens");
    check(tile.pens.at(0).color && *tile.pens.at(0).color == QColor(255, 0, 0), "a pen's own color");
    check(!tile.pens.at(1).color, "a pen without a color takes the ink");
    check(tile.pens.at(0).weight == 0.5 && tile.pens.at(0).lineCount == 2 && tile.pens.at(0).dots.size() == 2,
          "a pen's weight, lines and dots");
    check(!tile.pens.at(0).fills.isEmpty(), "a pen's fills");
  }

  // Tiles kept by chunk token.
  {
    DraftingTiles tiles;
    DraftingViewKey key;
    key.space = QStringLiteral("model");
    key.window = QRectF(0.0, 0.0, 100.0, 100.0);
    key.pixel = 0.5;
    check(tiles.known(key).isEmpty(), "nothing held at first");
    int fresh = -1;
    check(tiles.take(key, answerOf(QStringLiteral("s"), {QStringLiteral("1"), QStringLiteral("2")},
                                   QJsonArray{lineTile(QStringLiteral("1"), 0, 0, 10, 0),
                                              lineTile(QStringLiteral("2"), 0, 5, 10, 5)}),
                     &fresh),
          "the first answer taken");
    check(fresh == 2 && tiles.tileCount() == 2 && tiles.lineCount() == 2, "two tiles came");
    check(tiles.known(key) == QJsonArray{QStringLiteral("1"), QStringLiteral("2")}, "the tokens held, in draw order");
    // An edit: chunk 2 is now 3, chunk 1 as it was.
    check(tiles.take(key, answerOf(QStringLiteral("s"), {QStringLiteral("1"), QStringLiteral("3")},
                                   QJsonArray{lineTile(QStringLiteral("3"), 0, 6, 10, 6)}),
                     &fresh),
          "the edit's answer taken");
    check(fresh == 1 && tiles.tileCount() == 2, "only the edited chunk's tile came, the old one went");
    check(tiles.known(key) == QJsonArray{QStringLiteral("1"), QStringLiteral("3")}, "the tokens held after the edit");
    // Another window: nothing held for it.
    DraftingViewKey other = key;
    other.pixel = 0.25;
    check(tiles.known(other).isEmpty() && !tiles.holds(other), "the tokens are one window's and pixel's");
    // A token the answer counts on but did not send: asked again.
    check(!tiles.take(key, answerOf(QStringLiteral("s2"), {QStringLiteral("1")}, QJsonArray{}), &fresh),
          "a new style's answer without its tiles is refused");
    check(tiles.known(key).isEmpty(), "and the tiles are asked for again from scratch");
  }

  // Drawn faded (mitcad#5381: the rest of the space while a block or an
  // external reference is edited in place, a locked layer's entities): the
  // model hands the pen over with half its opacity, and its lines and
  // fills are painted half way between the ink and the background.
  {
    const auto paintedFill = [](const QJsonValue& alpha) {
      QJsonObject group{{QStringLiteral("fills"), listOf(listOf(QJsonArray{0, 0, 10, 0, 10, 10, 0, 10}))}};
      if (!alpha.isUndefined()) {
        group.insert(QStringLiteral("alpha"), alpha);
      }
      const QJsonObject tile{{QStringLiteral("token"), QStringLiteral("1")},
                             {QStringLiteral("entities"), 1},
                             {QStringLiteral("groups"), listOf(group)}};
      DraftingTiles tiles;
      DraftingViewKey key;
      key.space = QStringLiteral("model");
      key.window = QRectF(0.0, 0.0, 20.0, 20.0);
      key.pixel = 0.1;
      tiles.take(key, answerOf(QStringLiteral("s"), {QStringLiteral("1")}, listOf(tile)));
      QImage image(200, 200, QImage::Format_ARGB32_Premultiplied);
      image.fill(Qt::white);
      QPainter painter(&image);
      tiles.paint(painter, QTransform(10.0, 0.0, 0.0, -10.0, 20.0, 150.0), 4.0, Qt::black, Qt::white);
      painter.end();
      // The square's middle: 5,5 at 70,100 pixels.
      return QColor(image.pixel(70, 100));
    };
    check(nearColor(paintedFill(QJsonValue(QJsonValue::Undefined)), 0, 0, 0),
          "a pen without an alpha is painted in the full ink");
    const QColor faded = paintedFill(128);
    check(nearColor(faded, 127, 127, 127), "a faded pen is painted half way to the background");
  }

  // Polylines' widths (mitcad#6196): two that cross, each a band of
  // overlapping rings, are filled where the rings and the bands overlap
  // too.
  {
    QJsonArray bent;
    bent.append(QJsonArray{0, 4, 10, 4, 10, 6, 0, 6});
    bent.append(QJsonArray{8, 4, 10, 4, 10, 10, 8, 10});
    QJsonArray bands;
    bands.append(bent);
    bands.append(listOf(QJsonArray{4, 0, 6, 0, 6, 10, 4, 10}));
    const QJsonObject group{{QStringLiteral("bands"), bands}};
    const QJsonObject tile{{QStringLiteral("token"), QStringLiteral("1")},
                           {QStringLiteral("entities"), 2},
                           {QStringLiteral("groups"), listOf(group)}};
    DraftingTiles tiles;
    DraftingViewKey key;
    key.space = QStringLiteral("model");
    key.window = QRectF(0.0, 0.0, 20.0, 20.0);
    key.pixel = 0.1;
    tiles.take(key, answerOf(QStringLiteral("s"), {QStringLiteral("1")}, listOf(tile)));
    QImage image(200, 200, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::white);
    QPainter painter(&image);
    tiles.paint(painter, QTransform(10.0, 0.0, 0.0, -10.0, 20.0, 150.0), 4.0, Qt::black, Qt::white);
    painter.end();
    const auto at = [&image](double x, double y) {
      return QColor(image.pixel(qRound(20.0 + 10.0 * x), qRound(150.0 - 10.0 * y)));
    };
    check(nearColor(at(2.0, 5.0), 0, 0, 0), "a wide polyline is filled");
    check(nearColor(at(9.0, 5.0), 0, 0, 0), "where its own segments overlap too");
    check(nearColor(at(5.0, 5.0), 0, 0, 0), "and where two of them cross");
    check(nearColor(at(2.0, 8.0), 255, 255, 255), "and nowhere else");
  }

  // Painted where their space lies: 10 pixels a unit, y up.
  {
    DraftingTiles tiles;
    DraftingViewKey key;
    key.space = QStringLiteral("model");
    key.window = QRectF(0.0, 0.0, 20.0, 20.0);
    key.pixel = 0.1;
    tiles.take(key, answerOf(QStringLiteral("s"), {QStringLiteral("1")},
                             QJsonArray{lineTile(QStringLiteral("1"), 0, 0, 10, 0)}));
    QImage image(200, 200, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::white);
    QPainter painter(&image);
    const QTransform toDevice(10.0, 0.0, 0.0, -10.0, 20.0, 150.0);
    tiles.paint(painter, toDevice, 4.0, Qt::black, Qt::white);
    painter.end();
    check(inked(image, QPoint(70, 150)), "the line is drawn along y 0");
    check(!inked(image, QPoint(70, 120)), "and nowhere else");
  }

  // The drawing area against a stand-in of the model.
  {
    QList<QJsonObject> asked;
    DraftingCanvas canvas;
    canvas.setAsk([&asked](const QJsonObject& query) {
      asked.append(query);
      const QJsonArray known = query.value(QStringLiteral("known")).toArray();
      const QJsonArray tiles = known.contains(QStringLiteral("1"))
                                   ? QJsonArray{}
                                   : QJsonArray{lineTile(QStringLiteral("1"), 0, 0, 100, 100)};
      return answerOf(QStringLiteral("s"), {QStringLiteral("1")}, tiles);
    });
    canvas.resize(400, 300);
    canvas.show();
    canvas.setDrawing(QStringLiteral("D1"));
    // The file's active view is asked first (mitcad#5226); without one the
    // drawing area opens on the extents.
    check(asked.size() >= 2 &&
              asked.at(0).value(QStringLiteral("query")).toString() == QStringLiteral("drafting_named_views") &&
              asked.at(1).value(QStringLiteral("query")).toString() == QStringLiteral("drafting_view") &&
              asked.at(1).value(QStringLiteral("drawing")).toString() == QStringLiteral("D1"),
          "the drawing area asks the model's drafting_view for its extents");
    canvas.zoomWindow(QRectF(0.0, 0.0, 100.0, 100.0));
    QImage shown = canvas.grab().toImage();
    QCoreApplication::processEvents();
    shown = canvas.grab().toImage();
    const QJsonObject last = asked.last();
    // 3 pixels a unit: a pixel of 1/4 unit, the power of two under 1/3.
    check(last.value(QStringLiteral("pixel")).toDouble() == 0.25, "a power-of-two pixel");
    const QJsonArray window = last.value(QStringLiteral("window")).toArray();
    check(window.size() == 2 && window.at(0).toArray().at(0).toDouble() <= -100.0 &&
              window.at(1).toArray().at(0).toDouble() >= 200.0,
          "a window three times what is shown");
    const QPointF middle = canvas.toWidget(QPointF(50.0, 50.0)) * shown.devicePixelRatio();
    check(inked(shown, middle.toPoint()), "the tile's line is drawn");
    // A zoom within the power of two asks nothing.
    const qsizetype before = asked.size();
    canvas.zoomBy(1.05);
    QCoreApplication::processEvents();
    canvas.grab();
    check(asked.size() == before, "a small zoom asks nothing");
    // An edit: asked again with the tokens held.
    canvas.refresh();
    check(asked.size() == before + 1 &&
              asked.last().value(QStringLiteral("known")).toArray() == QJsonArray{QStringLiteral("1")},
          "an edit asks with the tokens held");
    check(canvas.tiles().tileCount() == 1, "the tile held stays");
    // The command line's Pan moves what is shown by its vector.
    const QPointF at = canvas.toWidget(QPointF(10.0, 10.0));
    canvas.applyViewChange(QJsonObject{{QStringLiteral("change"), QStringLiteral("pan")},
                                       {QStringLiteral("by"), QJsonArray{5.0, 0.0}}});
    const QPointF moved = canvas.toWidget(QPointF(10.0, 10.0));
    check(std::abs(moved.x() - at.x() - 5.0 * canvas.pixelsPerUnit()) < 1e-6 && std::abs(moved.y() - at.y()) < 1e-6,
          "Pan moves the drawing by its vector");
    canvas.applyViewChange(QJsonObject{{QStringLiteral("change"), QStringLiteral("previous")}});
    check(canvas.toWidget(QPointF(10.0, 10.0)) == at, "Zoom Previous goes back");
  }

  // The model space background (mitcad#5227): a dark one chosen on the
  // light theme paints the image again from the tiles held, asking the
  // model nothing, the line's ink white along it and the background's
  // color beside it; back to the theme's, black again.
  {
    int asks = 0;
    DraftingCanvas canvas;
    canvas.setAsk([&asks](const QJsonObject& query) {
      ++asks;
      const QJsonArray known = query.value(QStringLiteral("known")).toArray();
      const QJsonArray tiles = known.contains(QStringLiteral("1"))
                                   ? QJsonArray{}
                                   : QJsonArray{lineTile(QStringLiteral("1"), 0, 0, 100, 100)};
      return answerOf(QStringLiteral("s"), {QStringLiteral("1")}, tiles);
    });
    QPalette light = canvas.palette();
    light.setColor(QPalette::Window, QColor(0xf0, 0xf0, 0xf0));
    canvas.setPalette(light);
    canvas.resize(400, 300);
    canvas.show();
    canvas.setDrawing(QStringLiteral("D1"));
    canvas.zoomWindow(QRectF(0.0, 0.0, 100.0, 100.0));
    QImage shown = canvas.grab().toImage();
    QCoreApplication::processEvents();
    shown = canvas.grab().toImage();
    const QPoint onLine = (canvas.toWidget(QPointF(50.0, 50.0)) * shown.devicePixelRatio()).toPoint();
    const QPoint beside = (canvas.toWidget(QPointF(80.0, 20.0)) * shown.devicePixelRatio()).toPoint();
    check(inked(shown, onLine), "black ink on the light theme's background");
    const int before = asks;
    const QColor dark(0x20, 0x20, 0x20);
    canvas.setBackground(dark);
    shown = canvas.grab().toImage();
    check(asks == before, "a background change asks the model nothing");
    check(canvas.tiles().tileCount() == 1, "the tiles held are painted again");
    check(lightInked(shown, onLine), "white ink along the line on the dark background");
    check(shown.pixelColor(beside).rgb() == dark.rgb(), "the chosen background beside the line");
    canvas.setBackground(std::nullopt);
    shown = canvas.grab().toImage();
    check(asks == before, "back to the theme's asks nothing either");
    check(inked(shown, onLine), "black ink again on the theme's background");
  }

  // A hatch's gradient (mitcad#4746): read, and painted from its first
  // color to its last along its direction.
  {
    const QJsonObject gradient{{QStringLiteral("rings"), listOf(QJsonArray{0, 0, 10, 0, 10, 10, 0, 10})},
                               {QStringLiteral("kind"), QStringLiteral("linear")},
                               {QStringLiteral("angle"), 0.0},
                               {QStringLiteral("shift"), 0.0},
                               {QStringLiteral("colors"), QJsonArray{QStringLiteral("#0000ff"), QJsonValue()}}};
    const QJsonObject group{{QStringLiteral("gradients"), listOf(gradient)}};
    const QJsonObject tile{{QStringLiteral("token"), QStringLiteral("1")},
                           {QStringLiteral("entities"), 1},
                           {QStringLiteral("groups"), listOf(group)}};
    const auto parsed = mitcad::drawings::parseDraftingTile(tile);
    check(parsed.pens.size() == 1 && parsed.pens.at(0).gradients.size() == 1, "a tile's gradient");
    const auto& first = parsed.pens.at(0).gradients.at(0);
    check(first.kind == QStringLiteral("linear") && first.colors.size() == 2 && first.colors.at(0) &&
              *first.colors.at(0) == QColor(0, 0, 255) && !first.colors.at(1),
          "a gradient's kind and colors, the pen's when none");
    DraftingTiles tiles;
    DraftingViewKey key;
    key.space = QStringLiteral("model");
    key.window = QRectF(0.0, 0.0, 20.0, 20.0);
    key.pixel = 0.1;
    tiles.take(key, answerOf(QStringLiteral("s"), {QStringLiteral("1")}, listOf(tile)));
    QImage image(200, 200, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::white);
    QPainter painter(&image);
    const QTransform toDevice(10.0, 0.0, 0.0, -10.0, 20.0, 150.0);
    tiles.paint(painter, toDevice, 4.0, Qt::black, Qt::white);
    painter.end();
    const QColor left = image.pixelColor(22, 100);
    const QColor right = image.pixelColor(118, 100);
    check(left.blue() > 200 && left.red() < 60, "blue at the gradient's start");
    check(right.blue() < 60 && right.red() < 60 && right.green() < 60, "the ink at its end");
    check(qGray(image.pixel(160, 100)) > 240, "nothing outside its area");
  }

  // The Model tab's painting of a linear and a spherical gradient, which
  // the plot's PDF and SVG are compared with (mitcad#5034,
  // `core/model-drawing/src/plot_gradient_tests.rs`): the colors at the
  // pixels' centers as the writers' tests work them out.
  {
    // Linear from red to blue across the box.
    const QImage linear =
        paintedGradient(QStringLiteral("linear"), QStringLiteral("#ff0000"), QStringLiteral("#0000ff"));
    for (const int x : {30, 44, 70, 101, 115}) {
      const double t = (x + 0.5 - 20.0) / 100.0;
      check(nearColor(linear.pixelColor(x, 100), 255.0 * (1.0 - t), 0.0, 255.0 * t),
            "a linear gradient's colors as the plot's");
    }
    // Spherical: blue at the box's middle (70, 100) to yellow half its
    // width out, yellow beyond.
    const QImage spherical =
        paintedGradient(QStringLiteral("spherical"), QStringLiteral("#ffff00"), QStringLiteral("#0000ff"));
    for (const QPoint at : {QPoint(70, 100), QPoint(95, 100), QPoint(80, 70), QPoint(21, 51)}) {
      const double t = std::min(1.0, std::hypot(at.x() + 0.5 - 70.0, at.y() + 0.5 - 100.0) / 50.0);
      check(nearColor(spherical.pixelColor(at), 255.0 * t, 255.0 * t, 255.0 * (1.0 - t)),
            "a spherical gradient's colors as the plot's");
    }
  }

  // A text run wholly outside what the painter shows is not painted, its
  // font not asked for (mitcad#5321: a long text's runs off the screen
  // cost no font work); one inside it is, and without a visible area every
  // run is.
  {
    QStringList asked;
    mitcad::drawings::setDraftingFontResolver([&asked](const QString& font) -> std::optional<QFont> {
      asked << font;
      return std::nullopt;
    });
    const auto run = [](double x, const QString& font) {
      return QJsonObject{{QStringLiteral("at"), QJsonArray{x, 5.0}},   {QStringLiteral("height"), 3.0},
                         {QStringLiteral("rotation"), 0.0},           {QStringLiteral("width"), 6.0},
                         {QStringLiteral("text"), QStringLiteral("Item")}, {QStringLiteral("font"), font}};
    };
    QJsonArray texts;
    texts.append(run(2.0, QStringLiteral("Shown Family")));
    texts.append(run(30.0, QStringLiteral("Hidden Family")));
    const QJsonObject group{{QStringLiteral("texts"), texts}};
    const QJsonObject tile{{QStringLiteral("token"), QStringLiteral("1")},
                           {QStringLiteral("entities"), 2},
                           {QStringLiteral("groups"), listOf(group)}};
    DraftingTiles tiles;
    DraftingViewKey key;
    key.space = QStringLiteral("model");
    key.window = QRectF(0.0, 0.0, 40.0, 20.0);
    key.pixel = 0.1;
    tiles.take(key, answerOf(QStringLiteral("s"), {QStringLiteral("1")}, listOf(tile)));
    // At 10 pixels a unit: the first run 40 to 100 pixels across, the
    // second 320 to 380; the painter shows the first 200.
    QImage image(400, 200, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::white);
    const QTransform toDevice(10.0, 0.0, 0.0, -10.0, 20.0, 150.0);
    {
      QPainter painter(&image);
      tiles.paint(painter, toDevice, 4.0, Qt::black, Qt::white, QRectF(0.0, 0.0, 200.0, 200.0));
    }
    check(asked == QStringList{QStringLiteral("Shown Family")}, "only the run inside what is shown is painted");
    asked.clear();
    {
      QPainter painter(&image);
      tiles.paint(painter, toDevice, 4.0, Qt::black, Qt::white);
    }
    check(asked == QStringList{QStringLiteral("Hidden Family")}, "without a visible area every run is painted");
    mitcad::drawings::setDraftingFontResolver({});
  }
  return failures;
}
MITCAD_UNIT_TEST(draftingTilesTests);
