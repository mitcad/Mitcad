// SPDX-License-Identifier: MIT
// The 3D view's frame rate line (mitcad#7962): see FrameRateLine.hpp.
#include "FrameRateLine.hpp"

#include <algorithm>
#include <cmath>
#include <utility>
#include <vector>

#include <QDebug>
#include <QFont>
#include <QFontMetricsF>
#include <QImage>
#include <QPainter>
#include <QPalette>
#include <QSettings>
#include <QTimer>

#include <Aspect_TypeOfTriedronPosition.hxx>
#include <Graphic3d_TransformPers.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <NCollection_Vec2.hxx>

#include "../OcctViewer.hpp"
#include "../framework/TestSync.hpp"

namespace mitcad {

namespace {

const char* const kSetting = "diagnostics/showFrameRate";
// From the free area's edges, as the version watermark; and from what floats
// over the view.
constexpr double kMargin = 12.0;
constexpr double kGap = 6.0;
// Around the text, as in the view's labels (ViewLabels.cpp).
constexpr double kPaddingX = 6.0;
constexpr double kPaddingY = 2.0;
// A model that moved in no frame for so long rests.
constexpr int kModelRestMilliseconds = 1000;

} // namespace

bool frameRateShown() { return QSettings().value(QLatin1String(kSetting), false).toBool(); }

void setFrameRateShown(bool shown) {
  if (shown == frameRateShown()) {
    return;
  }
  if (shown) {
    QSettings().setValue(QLatin1String(kSetting), true);
  } else {
    QSettings().remove(QLatin1String(kSetting));
  }
  emit FrameRateNotifier::instance().shownChanged(shown);
}

FrameRateNotifier& FrameRateNotifier::instance() {
  static FrameRateNotifier notifier;
  return notifier;
}

FrameRateLine::FrameRateLine(OcctViewer& viewer, occ::handle<AIS_InteractiveContext> context,
                             std::function<void()> frame)
    : QObject(&viewer), m_viewer(viewer), m_context(std::move(context)), m_frame(std::move(frame)),
      m_card(new ViewCard()), m_modelTimer(new QTimer(this)) {
  m_modelTimer->setSingleShot(true);
  m_modelTimer->setInterval(kModelRestMilliseconds);
  connect(m_modelTimer, &QTimer::timeout, this, &FrameRateLine::modelRests);
  TestSync::watch(m_modelTimer);
  connect(&viewer, &OcctViewer::coveredChanged, this, &FrameRateLine::followPlace);
  connect(&viewer, &OcctViewer::overlayInsetsChanged, this, &FrameRateLine::followPlace);
  connect(&viewer, &OcctViewer::badgeAreaChanged, this, &FrameRateLine::followPlace);
}

void FrameRateLine::remove() {
  if (m_context->IsDisplayed(m_card)) {
    m_context->Remove(m_card, false);
  }
  qDebug().noquote() << QStringLiteral("View frame rate line: off");
}

QString FrameRateLine::text() const {
  const std::optional<FrameRate>& shown = m_meter.shown();
  return shown ? numbers(*shown) : tr("– fps");
}

QString FrameRateLine::numbers(const FrameRate& rate) {
  // A slow view's rate with a decimal: 1.4 and 0.6 are not both 1.
  return tr("%1 fps · %2 ms · MitCad %3 ms")
      .arg(rate.framesPerSecond, 0, 'f', rate.framesPerSecond < 9.95 ? 1 : 0)
      .arg(rate.frameMs, 0, 'f', 1)
      .arg(rate.drawMs, 0, 'f', 1);
}

void FrameRateLine::navigationStarted() {
  m_modelTimer->stop(); // one motion now: the navigation's frames count
  m_navigating = true;
  m_navigationMoved = false;
  m_meter.start();
}

void FrameRateLine::navigationEnded(const NavigationTiming& timing) {
  m_navigating = false;
  if (m_navigationMoved) {
    ended(timing);
  }
}

void FrameRateLine::modelRests() { ended(m_modelTiming); }

void FrameRateLine::ended(const NavigationTiming& timing) {
  m_meter.end(timing);
  if (text() != m_painted) {
    m_frame(); // the only frame it asks for: the final numbers
  } else {
    log();
  }
}

void FrameRateLine::frameDrawn(double beganMs, double drawMs, bool navigating, bool cameraMoved) {
  const bool modelMoved = std::exchange(m_modelMoves, false);
  if (navigating) {
    m_navigationMoved = m_navigationMoved || cameraMoved || modelMoved;
    m_meter.frame(beganMs, drawMs);
    return;
  }
  if (!modelMoved) {
    return; // a hover, a selection, the frame with the final numbers
  }
  if (!m_modelTimer->isActive()) {
    m_modelTiming.start();
    m_meter.start();
  }
  m_modelTiming.frame(beganMs, drawMs, NavigationTiming::None);
  m_meter.frame(beganMs, drawMs);
  m_modelTimer->start();
}

QSizeF FrameRateLine::cardSize() const {
  const QFontMetricsF metrics(m_viewer.font());
  double width = metrics.horizontalAdvance(text());
  if (m_meter.shown()) {
    // As wide as usual numbers take, so that the card keeps its size while
    // they change.
    width = std::max(width, metrics.horizontalAdvance(numbers({888.0, 88.8, 88.8})));
  }
  // A pixel around the card for its border.
  return {std::ceil(width + 2.0 * kPaddingX) + 2.0, std::ceil(metrics.height() + 2.0 * kPaddingY) + 2.0};
}

std::optional<QPointF> FrameRateLine::place(const QSizeF& size) const {
  std::vector<QRectF> keepOff;
  for (const QRect& card : m_viewer.coveredRects()) {
    keepOff.emplace_back(card);
  }
  for (const QRect& area : {m_viewer.overlayCubeArea(), m_viewer.badgeArea()}) {
    if (!area.isEmpty()) {
      keepOff.emplace_back(area);
    }
  }
  return frameRatePlace(size, m_viewer.uncoveredArea(), keepOff, kMargin, kGap);
}

void FrameRateLine::followPlace() {
  // Cards moved over a view that draws no frame of its own.
  if (m_ratio > 0.0 && place(m_size) != m_at) {
    m_frame();
  }
}

void FrameRateLine::paint() {
  QImage image = viewCardImage(m_size, m_ratio);
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  const QRectF card = QRectF(QPointF(0.0, 0.0), m_size).adjusted(1.0, 1.0, -1.0, -1.0);
  drawViewCard(painter, card, m_viewer.palette());
  painter.setFont(m_viewer.font());
  painter.setPen(m_viewer.palette().color(QPalette::WindowText));
  painter.drawText(card.adjusted(kPaddingX, 0.0, -kPaddingX, 0.0), Qt::AlignLeft | Qt::AlignVCenter, m_painted);
  painter.end();
  // Its origin at the image's lower left corner.
  m_card->setImage(image, QPoint(0, image.height()));
}

void FrameRateLine::beforeFrame(double nowMs) {
  if (m_takenOut) {
    return; // the frame is a picture without it
  }
  if ((m_navigating && m_navigationMoved) || m_modelTimer->isActive()) {
    m_meter.follow(nowMs);
  }
  const QString shown = text();
  const QString font = m_viewer.font().toString();
  const qint64 palette = m_viewer.palette().cacheKey();
  const qreal ratio = m_viewer.devicePixelRatioF();
  const bool looks = shown != m_painted || font != m_font || palette != m_palette || ratio != m_ratio;
  if (looks) {
    m_painted = shown;
    m_font = font;
    m_palette = palette;
    m_ratio = ratio;
    m_size = cardSize();
    paint();
  }
  const std::optional<QPointF> at = place(m_size);
  const bool moved = at != m_at || m_viewer.height() != m_height;
  if (!looks && !moved) {
    return;
  }
  m_at = at;
  m_height = m_viewer.height();
  if (at && moved) {
    // From the view's lower left corner to the image's.
    const NCollection_Vec2<int> offset(qRound(at->x() * m_ratio),
                                       qRound((m_height - at->y() - m_size.height()) * m_ratio));
    m_card->SetTransformPersistence(new Graphic3d_TransformPers(Graphic3d_TMF_2d, Aspect_TOTP_LEFT_LOWER, offset));
  }
  showViewCard(m_context, m_card, at.has_value(), Graphic3d_ZLayerId_TopOSD);
  if (!m_navigating && !m_modelTimer->isActive()) {
    log();
  }
}

void FrameRateLine::log() {
  const QString line =
      m_at ? QStringLiteral("View frame rate line: %1 at %2,%3 %4x%5")
                 .arg(m_painted)
                 .arg(qRound(m_at->x()))
                 .arg(qRound(m_at->y()))
                 .arg(qRound(m_size.width()))
                 .arg(qRound(m_size.height()))
           : QStringLiteral("View frame rate line: no room");
  if (line != m_logged) {
    m_logged = line;
    qDebug().noquote() << line;
  }
}

bool FrameRateLine::takeOut() {
  if (m_takenOut || !m_context->IsDisplayed(m_card)) {
    return false;
  }
  m_takenOut = true;
  m_context->Erase(m_card, false);
  return true;
}

void FrameRateLine::putBack() {
  m_takenOut = false;
  showViewCard(m_context, m_card, true, Graphic3d_ZLayerId_TopOSD);
}

} // namespace mitcad
