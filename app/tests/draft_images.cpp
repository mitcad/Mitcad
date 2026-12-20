// SPDX-License-Identifier: MIT
// Raster images of 2D drafting (mitcad#5219): an image of the tiles' JSON is
// read whole; its file is found where the model found it, against the
// design's folder or by its name there; it is decoded once, its pyramid's
// levels halve down to one pixel and are made when first asked for, and the
// level follows how many screen pixels a pixel of the file covers; its
// brightness and contrast change its tones and it is laid over white unless
// transparent; painted, it shows inside its clip and not outside it (the
// other way round inverted) and faded it is lighter. Plain Qt Gui.
#include "UnitTests.hpp"
#include "drawings/DraftImages.hpp"

#include <QColor>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QPainter>
#include <QPolygonF>
#include <QString>
#include <QTemporaryDir>
#include <QTransform>

#include <cstdio>
#include <cstdlib>

namespace {

using mitcad::drawings::DraftImageCache;
using mitcad::drawings::DraftImagePyramid;
using mitcad::drawings::DraftingImage;

// A 20 by 10 image, black, saved as a PNG.
bool saveBlack(const QString& path) {
  QImage image(20, 10, QImage::Format_ARGB32);
  image.fill(Qt::black);
  return image.save(path, "PNG");
}

// The image of 20 by 10 pixels on 0,0 to 20,10 of the space.
DraftingImage placed(const QString& file) {
  DraftingImage image;
  image.file = file;
  image.at = QPointF(0.0, 0.0);
  image.u = QPointF(20.0, 0.0);
  image.v = QPointF(0.0, 10.0);
  image.pixels = QSizeF(20.0, 10.0);
  return image;
}

// The space's 0,0 to 40,20 on a canvas of 40 by 20 pixels, y up.
QImage paintOn(const DraftingImage& image, int* level = nullptr) {
  QImage canvas(40, 20, QImage::Format_ARGB32);
  canvas.fill(Qt::white);
  QPainter painter(&canvas);
  const QTransform toDevice(1.0, 0.0, 0.0, -1.0, 0.0, 20.0);
  const int painted = mitcad::drawings::paintDraftingImage(painter, toDevice, image);
  painter.end();
  if (level != nullptr) {
    *level = painted;
  }
  return canvas;
}

// The canvas's grey at a point of the space.
int greyAt(const QImage& canvas, double x, double y) {
  return qGray(canvas.pixel(static_cast<int>(x), static_cast<int>(20.0 - y)));
}

} // namespace

int draftImagesTests() {
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_images: %s\n", message);
      ++failures;
    }
  };

  // An image of the tiles' JSON.
  {
    const QJsonObject json{{QStringLiteral("file"), QStringLiteral("pictures/site.png")},
                           {QStringLiteral("definition"), QStringLiteral("2A")},
                           {QStringLiteral("at"), QJsonArray{1.0, 2.0}},
                           {QStringLiteral("u"), QJsonArray{50.8, 0.0}},
                           {QStringLiteral("v"), QJsonArray{0.0, 25.4}},
                           {QStringLiteral("pixels"), QJsonArray{200.0, 100.0}},
                           {QStringLiteral("clip"), QJsonArray{0.0, 0.0, 10.0, 0.0, 10.0, 10.0, 0.0, 0.0}},
                           {QStringLiteral("inverted"), true},
                           {QStringLiteral("brightness"), 70},
                           {QStringLiteral("contrast"), 40},
                           {QStringLiteral("fade"), 30},
                           {QStringLiteral("transparent"), true}};
    const DraftingImage image = mitcad::drawings::parseDraftingImage(json);
    check(image.file == QStringLiteral("pictures/site.png") && image.definition == QStringLiteral("2A"),
          "its file and definition read");
    check(image.at == QPointF(1.0, 2.0) && image.u == QPointF(50.8, 0.0) && image.v == QPointF(0.0, 25.4),
          "its place read");
    check(image.pixels == QSizeF(200.0, 100.0) && image.clip.size() == 4 && image.inverted, "its clip read");
    check(image.brightness == 70 && image.contrast == 40 && image.fade == 30 && image.transparent,
          "its adjustments read");
  }

  // A pyramid of 200 by 100: nine levels, made when asked for.
  {
    QImage full(200, 100, QImage::Format_ARGB32);
    full.fill(Qt::gray);
    DraftImagePyramid pyramid(full);
    check(pyramid.levelCount() == 9, "200 by 100 halves in nine levels to one pixel");
    check(pyramid.levelSize(3) == QSize(25, 13), "the fourth level is 25 by 13");
    check(pyramid.madeLevels() == 1, "only the file's pixels are there at first");
    check(pyramid.level(2).size() == QSize(50, 25), "the third level made when asked for");
    check(pyramid.madeLevels() == 3, "and the one before it");
    check(pyramid.level(99).size() == QSize(1, 1), "past the last the last");
  }

  // The level follows the screen's pixels.
  {
    using mitcad::drawings::draftImageLevel;
    check(draftImageLevel(1.0, 9) == 0, "a pixel a pixel: the file's");
    check(draftImageLevel(4.0, 9) == 0, "zoomed in: the file's");
    check(draftImageLevel(0.5, 9) == 1, "half: the second level");
    check(draftImageLevel(0.24, 9) == 2, "under a quarter: the third");
    check(draftImageLevel(1e-6, 9) == 8, "far away: the last");
  }

  // Brightness, contrast and transparency.
  {
    QImage one(2, 1, QImage::Format_ARGB32);
    one.setPixel(0, 0, qRgba(0, 0, 0, 255));
    one.setPixel(1, 0, qRgba(0, 0, 0, 0));
    const QImage bright = mitcad::drawings::adjustDraftImage(one, 100, 50, true);
    check(qRed(bright.pixel(0, 0)) == 255, "brightness 100 lifts black to white");
    const QImage flat = mitcad::drawings::adjustDraftImage(one, 50, 0, true);
    check(std::abs(qRed(flat.pixel(0, 0)) - 128) <= 1, "contrast 0 makes it mid grey");
    const QImage over = mitcad::drawings::adjustDraftImage(one, 50, 50, false);
    check(qAlpha(over.pixel(1, 0)) == 255 && qRed(over.pixel(1, 0)) == 255,
          "not transparent: a clear pixel laid over white");
    const QImage kept = mitcad::drawings::adjustDraftImage(one, 50, 50, true);
    check(qAlpha(kept.pixel(1, 0)) == 0, "transparent: it stays clear");
  }

  QTemporaryDir dir;
  check(dir.isValid(), "a folder for the files");
  const QString folder = dir.path();
  QDir(folder).mkpath(QStringLiteral("pictures"));
  const QString site = QDir(folder).filePath(QStringLiteral("pictures/site.png"));
  check(saveBlack(site), "the image file written");

  // Found against the folder, where the model found it, by its name.
  {
    using mitcad::drawings::findDraftingImageFile;
    DraftingImage image = placed(QStringLiteral("pictures/site.png"));
    check(QFileInfo(findDraftingImageFile(image, folder)) == QFileInfo(site), "found against the folder");
    check(findDraftingImageFile(image, QString()).isEmpty(), "no folder: not found");
    image.found = site;
    check(findDraftingImageFile(image, QString()) == site, "where the model found it");
    DraftingImage moved = placed(QStringLiteral("elsewhere/site.png"));
    check(saveBlack(QDir(folder).filePath(QStringLiteral("site.png"))), "a copy beside the drawing");
    check(!findDraftingImageFile(moved, folder).isEmpty(), "a moved drawing's file by its name");
    check(findDraftingImageFile(placed(QStringLiteral("none.png")), folder).isEmpty(), "none there: none");
  }

  // Decoded once however often it is painted.
  {
    DraftImageCache& cache = DraftImageCache::shared();
    cache.clear();
    check(cache.pyramid(site) != nullptr, "the file decoded");
    check(cache.pyramid(site) != nullptr && cache.decodeCount() == 1, "asked again: not decoded again");
  }

  // Painted: inside its clip and not outside it, inverted the other way,
  // faded lighter.
  {
    mitcad::drawings::setDraftingImageFolder(folder);
    DraftingImage image = placed(QStringLiteral("pictures/site.png"));
    int level = -2;
    QImage canvas = paintOn(image, &level);
    check(level == 0, "a pixel a pixel: the file's level painted");
    check(greyAt(canvas, 10.5, 5.5) < 40, "the image painted where it lies");
    check(greyAt(canvas, 30.5, 5.5) > 215, "and nowhere else");
    image.clip = QPolygonF({QPointF(5.0, 2.0), QPointF(10.0, 2.0), QPointF(10.0, 8.0), QPointF(5.0, 8.0),
                            QPointF(5.0, 2.0)});
    canvas = paintOn(image);
    check(greyAt(canvas, 7.5, 5.5) < 40, "inside its clip: painted");
    check(greyAt(canvas, 15.5, 5.5) > 215, "outside its clip: not");
    image.inverted = true;
    canvas = paintOn(image);
    check(greyAt(canvas, 7.5, 5.5) > 215, "inverted: inside not painted");
    check(greyAt(canvas, 15.5, 5.5) < 40, "inverted: outside painted");
    image.inverted = false;
    image.clip.clear();
    image.fade = 50;
    canvas = paintOn(image);
    const int faded = greyAt(canvas, 10.5, 5.5);
    check(faded > 100 && faded < 160, "faded half: mid grey");
    image.fade = 0;
    image.file = QStringLiteral("pictures/none.png");
    check(paintOn(image, &level).pixel(10, 15) == QColor(Qt::white).rgba() && level == -1,
          "a file not there: nothing painted");
    mitcad::drawings::setDraftingImageFolder(QString());
  }
  return failures;
}
MITCAD_UNIT_TEST(draftImagesTests);
