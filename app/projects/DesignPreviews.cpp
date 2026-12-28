// SPDX-License-Identifier: MIT
#include "DesignPreviews.hpp"

#include <algorithm>
#include <iterator>
#include <utility>

#include <QDateTime>
#include <QFileInfo>
#include <QIconEngine>
#include <QList>
#include <QMetaObject>
#include <QPainter>
#include <QPainterPath>
#include <QPixmap>
#include <QPointF>
#include <QRect>
#include <QRectF>
#include <QSizeF>

#include "../files/RecentDesigns.hpp"
#include "../framework/UiSizes.hpp"

namespace mitcad {
namespace {

// How many pictures come to the rows at once: a large project's first ones
// show while the others are read.
constexpr qsizetype kBatch = 32;

class DesignRowIconEngine : public QIconEngine {
public:
  DesignRowIconEngine(QImage picture, QIcon preset, const QSize& slot, int iconSide)
      : m_picture(std::move(picture)), m_preset(std::move(preset)), m_slot(slot), m_iconSide(iconSide) {}

  QIconEngine* clone() const override { return new DesignRowIconEngine(m_picture, m_preset, m_slot, m_iconSide); }
  QString key() const override { return QStringLiteral("mitcad-design-row"); }

  // The slot, listed so that the icon is not taken for empty.
  QList<QSize> availableSizes(QIcon::Mode, QIcon::State) override { return {m_slot}; }
  QSize actualSize(const QSize& size, QIcon::Mode, QIcon::State) override {
    return m_slot.scaled(size, Qt::KeepAspectRatio);
  }

  QPixmap pixmap(const QSize& size, QIcon::Mode mode, QIcon::State state) override {
    return scaledPixmap(size, mode, state, 1.0);
  }

  QPixmap scaledPixmap(const QSize& size, QIcon::Mode mode, QIcon::State state, qreal scale) override {
    const QSize device(qRound(size.width() * scale), qRound(size.height() * scale));
    if (device.isEmpty()) {
      return QPixmap();
    }
    QPixmap pixmap(device);
    pixmap.fill(Qt::transparent);
    pixmap.setDevicePixelRatio(scale);
    QPainter painter(&pixmap);
    paint(&painter, QRect(QPoint(0, 0), size), mode, state);
    painter.end();
    return pixmap;
  }

  void paint(QPainter* painter, const QRect& rect, QIcon::Mode mode, QIcon::State state) override {
    if (rect.isEmpty() || m_slot.isEmpty()) {
      return;
    }
    if (m_picture.isNull()) {
      const double scale = static_cast<double>(rect.width()) / m_slot.width();
      const int side = std::min({qRound(m_iconSide * scale), rect.width(), rect.height()});
      const QRect icon(rect.left() + (rect.width() - side) / 2, rect.top() + (rect.height() - side) / 2, side, side);
      m_preset.paint(painter, icon, Qt::AlignCenter, mode, state);
      return;
    }
    QRectF drawn(QPointF(0, 0), QSizeF(m_picture.size()).scaled(QSizeF(rect.size()), Qt::KeepAspectRatio));
    drawn.moveCenter(QRectF(rect).center());
    const double radius = std::min<double>(kControlRadius, drawn.height() / 4);
    QPainterPath corners;
    corners.addRoundedRect(drawn, radius, radius);
    painter->save();
    painter->setRenderHints(QPainter::Antialiasing | QPainter::SmoothPixmapTransform);
    painter->setClipPath(corners, Qt::IntersectClip);
    painter->drawImage(drawn, m_picture);
    painter->restore();
  }

private:
  QImage m_picture;
  QIcon m_preset;
  QSize m_slot;
  int m_iconSide;
};

} // namespace

DesignPreviews::DesignPreviews(Changed changed, QObject* parent) : QObject(parent), m_changed(std::move(changed)) {
  m_pool.setMaxThreadCount(1);
}

DesignPreviews::~DesignPreviews() {
  // The reading thread hands its answers to this object: it ends first.
  m_stop = true;
  m_pool.waitForDone();
}

void DesignPreviews::setDesigns(const QStringList& designs, const QSize& pixels) {
  m_designs = QSet<QString>(designs.cbegin(), designs.cend());
  if (pixels != m_pixels) {
    m_pixels = pixels;
    m_held.clear();
  }
  for (auto it = m_held.begin(); it != m_held.end();) {
    it = m_designs.contains(it.key()) ? std::next(it) : m_held.erase(it);
  }
  m_waiting = designs;
  start();
}

void DesignPreviews::look(const QString& design) {
  if (!m_designs.contains(design)) {
    return;
  }
  if (!m_waiting.contains(design)) {
    m_waiting << design;
  }
  start();
}

void DesignPreviews::start() {
  if (m_running || m_waiting.isEmpty()) {
    return; // what waits is read after the read under way
  }
  QVector<Request> requests;
  requests.reserve(m_waiting.size());
  for (const QString& design : std::as_const(m_waiting)) {
    Request request;
    request.design = design;
    request.preview = recent::designPreviewPath(design);
    if (const auto held = m_held.constFind(design); held != m_held.cend()) {
      request.known = true;
      request.time = held->time;
      request.size = held->size;
    }
    requests << request;
  }
  m_waiting.clear();
  m_running = true;
  m_pool.start([this, requests, pixels = m_pixels] {
    QVector<Found> found;
    const auto hand = [this, &found, pixels] {
      if (!found.isEmpty()) {
        QMetaObject::invokeMethod(this, [this, found, pixels] { take(found, pixels); }, Qt::QueuedConnection);
        found.clear();
      }
    };
    for (const Request& request : requests) {
      if (m_stop) {
        return;
      }
      Found one;
      one.design = request.design;
      // Its time before its content: a save in between is found by the next
      // look.
      const QFileInfo file(request.preview);
      if (!request.preview.isEmpty() && file.isFile()) {
        one.held.time = file.lastModified().toMSecsSinceEpoch();
        one.held.size = file.size();
      }
      if (request.known && one.held.time == request.time && one.held.size == request.size) {
        continue;
      }
      if (one.held.size > 0) {
        // Empty when the file is no picture: a design without a preview.
        QImage picture(request.preview);
        if (picture.width() > pixels.width() || picture.height() > pixels.height()) {
          picture = picture.scaled(pixels, Qt::KeepAspectRatio, Qt::SmoothTransformation);
        }
        one.held.picture = picture;
      }
      found << one;
      if (found.size() >= kBatch) {
        hand();
      }
    }
    hand();
    QMetaObject::invokeMethod(
        this,
        [this] {
          m_running = false;
          start();
        },
        Qt::QueuedConnection);
  });
}

void DesignPreviews::take(const QVector<Found>& found, const QSize& pixels) {
  if (pixels != m_pixels) {
    return; // read for another size: setDesigns asked for all again
  }
  QStringList changed;
  for (const Found& one : found) {
    if (m_designs.contains(one.design)) {
      m_held.insert(one.design, one.held);
      changed << one.design;
    }
  }
  if (!changed.isEmpty() && m_changed) {
    m_changed(changed);
  }
}

QIcon designRowIcon(const QImage& picture, const QIcon& preset, const QSize& slot, int iconSide) {
  return QIcon(new DesignRowIconEngine(picture, preset, slot, iconSide));
}

} // namespace mitcad
