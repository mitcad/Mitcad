// SPDX-License-Identifier: MIT
#pragma once

// Raster images of 2D drafting in the drafting views (mitcad#5219,
// app/COMMANDS.md "2D drafting: images and PDF underlays"): the tiles of the
// model's `drafting_view` hand each shown image over with its file, its
// place (the outer corner of its lower left pixel and its whole width and
// height as vectors), its clip boundary and its brightness, contrast, fade
// and transparency; the model draws its frame. Here the file is found (where
// the model last found it, else its stored path against the design's
// folder, else its name there), decoded once into a pyramid of resolutions
// (each level half the one before, built when first needed) and painted
// from the level the view's pixels need, so that a repaint never touches
// the whole file. PNG, JPEG, BMP, GIF and TIFF through Qt's image readers.

#include <memory>

#include <QHash>
#include <QImage>
#include <QJsonObject>
#include <QPointF>
#include <QPolygonF>
#include <QSize>
#include <QSizeF>
#include <QString>
#include <QVector>

#include "DraftingTiles.hpp"

class QPainter;
class QTransform;

namespace mitcad::drawings {

// Installs paintDraftingImage as the tiles' painter of images
// (setDraftingImagePainter); the app does once, its drawing workspace.
void installDraftingImages();

// The design's folder the views find images' relative paths against
// (empty while the design is not saved).
void setDraftingImageFolder(const QString& folder);
QString draftingImageFolder();

// The image's file on this computer: where the model found it, else its
// stored path against `folder`, else its name in `folder`; empty when none
// is there.
QString findDraftingImageFile(const DraftingImage& image, const QString& folder);

// A decoded image's resolutions: level 0 the file's pixels, each next level
// half the one before (rounded up), down to one pixel; a level is made from
// the one before when it is first asked for.
class DraftImagePyramid {
public:
  explicit DraftImagePyramid(QImage full);
  QSize fullSize() const { return m_levels.isEmpty() ? QSize() : m_levels.first().size(); }
  int levelCount() const { return m_count; }
  // The size of a level without making it.
  QSize levelSize(int level) const;
  // A level, made now if it was not.
  const QImage& level(int level);
  // How many levels were made (level 0 included).
  int madeLevels() const { return static_cast<int>(m_levels.size()); }

private:
  QVector<QImage> m_levels;
  int m_count = 0;
};

// The level of `levelCount` that holds at least one pixel for each pixel
// of the screen: `screenPerImage` is how many screen pixels one pixel of
// the file covers (along its longer side).
int draftImageLevel(double screenPerImage, int levelCount);

// A level with an image's brightness and contrast (50 and 50 leave it as it
// is; 0 to 100), laid over white unless `transparent`.
QImage adjustDraftImage(const QImage& image, int brightness, int contrast, bool transparent);

// The decoded images, each file once (by its path and its time of change),
// and their adjusted levels; for the GUI thread.
class DraftImageCache {
public:
  static DraftImageCache& shared();
  // The file's pyramid; none when it does not read as an image.
  std::shared_ptr<DraftImagePyramid> pyramid(const QString& path);
  // A level of the file with an image's adjustments.
  QImage adjusted(const QString& path, int level, int brightness, int contrast, bool transparent);
  // How many files were decoded since the cache was made or cleared.
  int decodeCount() const { return m_decodes; }
  void clear();

private:
  struct Entry {
    qint64 changed = 0;
    std::shared_ptr<DraftImagePyramid> pyramid;
  };
  QHash<QString, Entry> m_files;
  QHash<QString, QImage> m_adjusted;
  int m_decodes = 0;
};

// Paints an image under its frame: the level its size on the device needs,
// clipped (inverted: what is outside the boundary), faded. `toDevice` maps
// the space's coordinates to the painter's. Returns the level painted, -1
// when its file is not found or does not read.
int paintDraftingImage(QPainter& painter, const QTransform& toDevice, const DraftingImage& image);

} // namespace mitcad::drawings
