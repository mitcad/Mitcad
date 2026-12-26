// SPDX-License-Identifier: MIT
#include "view/PlaneNormalMarkers.hpp"

#include <cmath>
#include <utility>

#include <QObject>
#include <QPainter>
#include <QPointF>
#include <QStringList>
#include <QtLogging>

#include <gp_Vec.hxx>

#include "OcctViewer.hpp"
#include "framework/PointingMarker.hpp"

namespace mitcad {
namespace {

PointingMarkerPlace placeOf(const PlaneNormalMarkers::Marker& marker, const OcctViewer& viewer) {
  PointingMarkerPlace place;
  place.origin = viewer.toWidgetF(marker.origin);
  place.tip = place.origin;
  const gp_Dir view = viewer.viewDirection();
  place.away = marker.normal.Dot(view) > 0.0;
  if (!pointingMarkerEndOn(marker.normal, view)) {
    const QPointF way = viewer.toWidgetF(marker.origin.Translated(gp_Vec(marker.normal))) - place.origin;
    const double length = std::hypot(way.x(), way.y());
    if (length > 1e-9) {
      place.tip = place.origin + way * (kPointingMarkerLength / length);
    }
  }
  return place;
}

bool onScreen(const QPointF& p) { return std::isfinite(p.x()) && std::isfinite(p.y()); }

} // namespace

PlaneNormalMarkers::PlaneNormalMarkers(OcctViewer& viewer) : QWidget(&viewer), m_viewer(viewer) {
  setObjectName(QStringLiteral("planeNormalMarkers"));
  setAttribute(Qt::WA_TransparentForMouseEvents);
  setAttribute(Qt::WA_NoSystemBackground);
  resize(viewer.size());
  hide();
  connect(&viewer, &OcctViewer::viewChanged, this, [this] { follow(); });
  connect(&viewer, &OcctViewer::navigationFinished, this, [this] { follow(); });
  connect(&viewer, &OcctViewer::backgroundToneChanged, this, [this] { follow(); });
}

void PlaneNormalMarkers::setMarkers(std::vector<Marker> markers) {
  m_markers = std::move(markers);
  if (m_markers.empty()) {
    hide();
    m_drawnKey.clear();
    logMarkers();
    return;
  }
  if (isHidden()) {
    show();
    lower(); // under the view's own buttons and cards
  }
  follow();
}

QString PlaneNormalMarkers::placesKey() const {
  QStringList places;
  for (const Marker& marker : m_markers) {
    const PointingMarkerPlace place = placeOf(marker, m_viewer);
    places << QStringLiteral("%1,%2 %3,%4 %5")
                  .arg(place.origin.x(), 0, 'f', 1)
                  .arg(place.origin.y(), 0, 'f', 1)
                  .arg(place.tip.x(), 0, 'f', 1)
                  .arg(place.tip.y(), 0, 'f', 1)
                  .arg(place.away ? 1 : 0);
  }
  places << (m_viewer.backgroundDark() ? QStringLiteral("dark") : QStringLiteral("light"));
  return places.join(QLatin1Char(';'));
}

void PlaneNormalMarkers::follow() {
  if (m_markers.empty()) {
    return;
  }
  if (geometry() != m_viewer.rect()) {
    setGeometry(m_viewer.rect());
  }
  const QString key = placesKey();
  if (key != m_drawnKey) {
    m_drawnKey = key;
    update();
  }
  if (!m_viewer.isNavigating()) {
    logMarkers();
  }
}

void PlaneNormalMarkers::logMarkers() {
  const auto number = [](double value) { return QString::number(std::abs(value) < 5e-4 ? 0.0 : value, 'f', 3); };
  const bool dark = m_viewer.backgroundDark();
  QStringList lines;
  for (const Marker& marker : m_markers) {
    lines << QStringLiteral("Plane normal %1%2 world %3,%4,%5 direction %6,%7,%8 color %9 on a %10 view")
                 .arg(marker.uid, marker.occurrence.isEmpty() ? QString() : QStringLiteral(" in ") + marker.occurrence,
                      number(marker.origin.X()), number(marker.origin.Y()), number(marker.origin.Z()),
                      number(marker.normal.X()), number(marker.normal.Y()), number(marker.normal.Z()),
                      pointingMarkerInk(dark).name())
                 .arg(dark ? QStringLiteral("dark") : QStringLiteral("light"));
  }
  if (lines.isEmpty()) {
    lines << QStringLiteral("Plane normal none");
  }
  const QString text = lines.join(QLatin1Char('\n'));
  if (text == m_logged) {
    return;
  }
  m_logged = text;
  for (const QString& line : std::as_const(lines)) {
    qDebug().noquote() << line;
  }
}

void PlaneNormalMarkers::paintEvent(QPaintEvent*) {
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  for (const Marker& marker : m_markers) {
    PointingMarkerPlace place = placeOf(marker, m_viewer);
    if (!onScreen(place.origin) || !onScreen(place.tip)) {
      continue;
    }
    place.caption = QObject::tr("Plane normal"); // as in a command's preview
    drawPointingMarker(painter, place, m_viewer.backgroundDark());
  }
}

} // namespace mitcad
