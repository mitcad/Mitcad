// SPDX-License-Identifier: MIT
#include "DraftImages.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QColor>
#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QImageReader>
#include <QPainter>
#include <QPainterPath>
#include <QRectF>
#include <QTransform>

namespace mitcad::drawings {
namespace {

QString& imageFolder() {
  static QString folder;
  return folder;
}

// The most adjusted levels kept; past them the oldest are dropped.
constexpr int kAdjustedKept = 48;

// The image's own pixels (x right, y down, the file's size) to the
// space's coordinates.
QTransform imageToSpace(const DraftingImage& image) {
  const double w = image.pixels.width();
  const double h = image.pixels.height();
  if (!(w > 0.0) || !(h > 0.0)) {
    return {};
  }
  return QTransform(image.u.x() / w, image.u.y() / w, -image.v.x() / h, -image.v.y() / h,
                    image.at.x() + image.v.x(), image.at.y() + image.v.y());
}

int byteOf(double value) { return std::clamp(static_cast<int>(std::lround(value)), 0, 255); }

} // namespace

void installDraftingImages() {
  setDraftingImagePainter([](QPainter& painter, const QTransform& toDevice, const DraftingImage& image) {
    paintDraftingImage(painter, toDevice, image);
  });
}

void setDraftingImageFolder(const QString& folder) { imageFolder() = folder; }

QString draftingImageFolder() { return imageFolder(); }

QString findDraftingImageFile(const DraftingImage& image, const QString& folder) {
  if (!image.found.isEmpty() && QFileInfo(image.found).isFile()) {
    return image.found;
  }
  QString stored = image.file;
  stored.replace(QLatin1Char('\\'), QLatin1Char('/'));
  if (stored.isEmpty()) {
    return {};
  }
  const QFileInfo as(stored);
  if (as.isAbsolute()) {
    if (as.isFile()) {
      return as.absoluteFilePath();
    }
  } else if (!folder.isEmpty()) {
    const QFileInfo relative(QDir(folder).filePath(stored));
    if (relative.isFile()) {
      return relative.absoluteFilePath();
    }
  }
  // A drawing moved with its files: the file's name in the folder.
  if (!folder.isEmpty()) {
    const QFileInfo beside(QDir(folder).filePath(as.fileName()));
    if (beside.isFile()) {
      return beside.absoluteFilePath();
    }
  }
  return {};
}

DraftImagePyramid::DraftImagePyramid(QImage full) {
  if (full.isNull()) {
    return;
  }
  QSize size = full.size();
  m_count = 1;
  while (size.width() > 1 || size.height() > 1) {
    size = QSize((size.width() + 1) / 2, (size.height() + 1) / 2);
    ++m_count;
  }
  m_levels.append(full.convertToFormat(QImage::Format_ARGB32));
}

QSize DraftImagePyramid::levelSize(int level) const {
  QSize size = fullSize();
  for (int i = 0; i < level && (size.width() > 1 || size.height() > 1); ++i) {
    size = QSize((size.width() + 1) / 2, (size.height() + 1) / 2);
  }
  return size;
}

const QImage& DraftImagePyramid::level(int level) {
  static const QImage none;
  if (m_levels.isEmpty()) {
    return none;
  }
  level = std::clamp(level, 0, m_count - 1);
  while (m_levels.size() <= level) {
    const QImage& before = m_levels.last();
    const QSize next((before.width() + 1) / 2, (before.height() + 1) / 2);
    m_levels.append(before.scaled(next, Qt::IgnoreAspectRatio, Qt::SmoothTransformation));
  }
  return m_levels.at(level);
}

int draftImageLevel(double screenPerImage, int levelCount) {
  if (levelCount <= 1 || !(screenPerImage > 0.0) || !std::isfinite(screenPerImage)) {
    return 0;
  }
  // Level k holds one pixel for 2^k of the file's: enough while
  // 2^k * screenPerImage stays at least 1.
  const int level = static_cast<int>(std::floor(std::log2(1.0 / screenPerImage)));
  return std::clamp(level, 0, levelCount - 1);
}

QImage adjustDraftImage(const QImage& image, int brightness, int contrast, bool transparent) {
  QImage out = image.convertToFormat(QImage::Format_ARGB32);
  const bool plain = brightness == 50 && contrast == 50;
  if (plain && transparent) {
    return out;
  }
  // Contrast 50 keeps the tones, 0 makes every pixel mid grey, 100 doubles
  // their distance from it; brightness moves them by up to all the way.
  const double factor = std::clamp(contrast, 0, 100) / 50.0;
  const double shift = (std::clamp(brightness, 0, 100) - 50) * 255.0 / 50.0;
  for (int y = 0; y < out.height(); ++y) {
    auto* row = reinterpret_cast<QRgb*>(out.scanLine(y));
    for (int x = 0; x < out.width(); ++x) {
      const QRgb p = row[x];
      const auto tone = [&](int c) { return byteOf((c - 127.5) * factor + 127.5 + shift); };
      int r = plain ? qRed(p) : tone(qRed(p));
      int g = plain ? qGreen(p) : tone(qGreen(p));
      int b = plain ? qBlue(p) : tone(qBlue(p));
      int a = qAlpha(p);
      if (!transparent && a < 255) {
        // Laid over white paper.
        const double k = a / 255.0;
        r = byteOf(r * k + 255.0 * (1.0 - k));
        g = byteOf(g * k + 255.0 * (1.0 - k));
        b = byteOf(b * k + 255.0 * (1.0 - k));
        a = 255;
      }
      row[x] = qRgba(r, g, b, a);
    }
  }
  return out;
}

DraftImageCache& DraftImageCache::shared() {
  static DraftImageCache cache;
  return cache;
}

std::shared_ptr<DraftImagePyramid> DraftImageCache::pyramid(const QString& path) {
  const QFileInfo info(path);
  if (!info.isFile()) {
    return nullptr;
  }
  const qint64 changed = info.lastModified().toMSecsSinceEpoch();
  const auto found = m_files.constFind(path);
  if (found != m_files.cend() && found->changed == changed) {
    return found->pyramid;
  }
  QImageReader reader(path);
  reader.setAutoTransform(true);
  QImage full = reader.read();
  ++m_decodes;
  // A file changed: its adjusted levels go with it.
  for (auto it = m_adjusted.begin(); it != m_adjusted.end();) {
    if (it.key().startsWith(path + QLatin1Char('|'))) {
      it = m_adjusted.erase(it);
    } else {
      ++it;
    }
  }
  Entry entry;
  entry.changed = changed;
  if (!full.isNull()) {
    entry.pyramid = std::make_shared<DraftImagePyramid>(std::move(full));
  }
  m_files.insert(path, entry);
  return entry.pyramid;
}

QImage DraftImageCache::adjusted(const QString& path, int level, int brightness, int contrast, bool transparent) {
  const std::shared_ptr<DraftImagePyramid> p = pyramid(path);
  if (!p) {
    return {};
  }
  const QString key = QStringLiteral("%1|%2|%3|%4|%5")
                          .arg(path)
                          .arg(level)
                          .arg(brightness)
                          .arg(contrast)
                          .arg(transparent ? 1 : 0);
  const auto found = m_adjusted.constFind(key);
  if (found != m_adjusted.cend()) {
    return found.value();
  }
  if (m_adjusted.size() >= kAdjustedKept) {
    m_adjusted.clear();
  }
  const QImage made =
      adjustDraftImage(p->level(level), brightness, contrast, transparent).convertToFormat(QImage::Format_ARGB32_Premultiplied);
  m_adjusted.insert(key, made);
  return made;
}

void DraftImageCache::clear() {
  m_files.clear();
  m_adjusted.clear();
  m_decodes = 0;
}

int paintDraftingImage(QPainter& painter, const QTransform& toDevice, const DraftingImage& image) {
  const QString path = findDraftingImageFile(image, draftingImageFolder());
  if (path.isEmpty() || image.fade >= 100) {
    return -1;
  }
  DraftImageCache& cache = DraftImageCache::shared();
  const std::shared_ptr<DraftImagePyramid> pyramid = cache.pyramid(path);
  if (!pyramid) {
    return -1;
  }
  const QTransform toImageDevice = imageToSpace(image) * toDevice;
  // How many device pixels one pixel of the drawing's image covers, along
  // its longer side; the file may have more pixels than the drawing says.
  const QSize full = pyramid->fullSize();
  if (full.isEmpty()) {
    return -1;
  }
  const double fileX = image.pixels.width() / full.width();
  const double fileY = image.pixels.height() / full.height();
  const QPointF o = toImageDevice.map(QPointF(0.0, 0.0));
  const QPointF ax = toImageDevice.map(QPointF(fileX, 0.0));
  const QPointF ay = toImageDevice.map(QPointF(0.0, fileY));
  const double screenPerImage =
      std::max(std::hypot(ax.x() - o.x(), ax.y() - o.y()), std::hypot(ay.x() - o.x(), ay.y() - o.y()));
  const int level = draftImageLevel(screenPerImage, pyramid->levelCount());
  const QImage picture = cache.adjusted(path, level, image.brightness, image.contrast, image.transparent);
  if (picture.isNull()) {
    return -1;
  }
  // The level's pixels to the image's own (the drawing's pixel count).
  const QTransform levelToImage = QTransform::fromScale(image.pixels.width() / picture.width(),
                                                        image.pixels.height() / picture.height());
  painter.save();
  if (image.clip.size() >= 3) {
    QPainterPath keep;
    keep.setFillRule(Qt::OddEvenFill);
    if (image.inverted) {
      QPolygonF whole;
      whole << image.at << image.at + image.u << image.at + image.u + image.v << image.at + image.v;
      keep.addPolygon(whole);
      keep.closeSubpath();
    }
    keep.addPolygon(image.clip);
    keep.closeSubpath();
    painter.setClipPath(toDevice.map(keep), Qt::IntersectClip);
  }
  // A PDF page's image within the page's clip (mitcad#5319).
  if (!image.pageClip.isEmpty()) {
    painter.setClipPath(toDevice.map(image.pageClip), Qt::IntersectClip);
  }
  painter.setOpacity(painter.opacity() * (1.0 - image.fade / 100.0));
  painter.setRenderHint(QPainter::SmoothPixmapTransform, true);
  painter.setTransform(levelToImage * toImageDevice, true);
  painter.drawImage(QPointF(0.0, 0.0), picture);
  painter.restore();
  return level;
}

} // namespace mitcad::drawings
