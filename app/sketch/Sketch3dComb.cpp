// SPDX-License-Identifier: MIT
// The 3D sketch's curvature comb (mitcad#3636, Sketch3dController.hpp
// "Curvature comb"): the curves the comb is for, the curvature_comb query
// in the sketch's local coordinates (the model's solved curves, or a
// drag's live geometry as `geometry3` items) and the log line.
#include "Sketch3dController.hpp"

#include <cmath>
#include <exception>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QSettings>
#include <QtLogging>

namespace mitcad::sketch {
namespace {

constexpr double kTau = 6.283185307179586476925286766559;

std::optional<Xyz> pointValue(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  if (a.size() < 3) {
    return std::nullopt;
  }
  return Xyz{a.at(0).toDouble(), a.at(1).toDouble(), a.at(2).toDouble()};
}

QJsonArray xyzJson(const Xyz& p) { return QJsonArray{p[0], p[1], p[2]}; }

// A curve's geometry as the query's `geometry3` item takes it (the
// `sketch3d` query's reference-curve form, in local coordinates), from its
// points and its geometry as the query or a drag's preview gives it: a
// spline by its control net, an arc and a circle as conics; empty for
// another curve, which is read from the model instead.
template <typename PointAt>
QJsonObject combGeometry(const Sketch3dCurve& curve, const QJsonObject& geometry, PointAt pointAt) {
  const auto at = [&pointAt, &curve](const char* key) {
    return pointAt(curve.json.value(QString::fromLatin1(key)).toString());
  };
  if (curve.type == QStringLiteral("spline") || curve.type == QStringLiteral("fitted_spline")) {
    const QJsonArray control = geometry.value(QStringLiteral("control_points")).toArray();
    if (control.isEmpty()) {
      return QJsonObject();
    }
    return {{QStringLiteral("kind"), QStringLiteral("bspline")},
            {QStringLiteral("degree"), geometry.value(QStringLiteral("degree"))},
            {QStringLiteral("poles"), control},
            {QStringLiteral("weights"), geometry.value(QStringLiteral("weights")).toArray()},
            {QStringLiteral("knots"), geometry.value(QStringLiteral("knots")).toArray()}};
  }
  const bool arc = curve.type == QStringLiteral("arc");
  if (!arc && curve.type != QStringLiteral("circle")) {
    return QJsonObject();
  }
  const std::optional<Xyz> center = at("center");
  const std::optional<Xyz> given = pointValue(geometry.value(QStringLiteral("normal")));
  const std::optional<Xyz> normal = given ? unit(*given) : std::nullopt;
  if (!center || !normal) {
    return QJsonObject();
  }
  Xyz start{};
  double radius = 0.0;
  if (arc) {
    const std::optional<Xyz> from = at("start");
    if (!from) {
      return QJsonObject();
    }
    start = *from;
    radius = distance(start, *center);
  } else {
    radius = geometry.value(QStringLiteral("radius")).toDouble();
    const Xyz other = std::abs((*normal)[0]) < 0.9 ? Xyz{1.0, 0.0, 0.0} : Xyz{0.0, 1.0, 0.0};
    const std::optional<Xyz> across = unit(cross(*normal, other));
    if (!across) {
      return QJsonObject();
    }
    start = add(*center, scaled(*across, radius));
  }
  const std::optional<Xyz> xAxis = unit(sub(start, *center));
  if (!xAxis || !(radius > 0.0)) {
    return QJsonObject();
  }
  return {{QStringLiteral("kind"), QStringLiteral("conic")},
          {QStringLiteral("center"), xyzJson(*center)},
          {QStringLiteral("normal"), xyzJson(*normal)},
          {QStringLiteral("x_axis"), xyzJson(*xAxis)},
          {QStringLiteral("major"), radius},
          {QStringLiteral("minor"), radius},
          {QStringLiteral("start"), 0.0},
          {QStringLiteral("end"), arc ? geometry.value(QStringLiteral("sweep")).toDouble() : kTau},
          {QStringLiteral("closed"), !arc}};
}

} // namespace

void Sketch3dController::setShowCurvatureComb(bool on) {
  if (on == m_showComb) {
    return;
  }
  m_showComb = on;
  QSettings().setValue(QStringLiteral("sketch3d/curvatureComb"), on);
  // For UI tests.
  qDebug().noquote() << QStringLiteral("3D sketch curvature comb %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  refreshCurvatureComb();
  emit changed();
}

void Sketch3dController::refreshCurvatureComb() {
  m_combScale = 0.0;
  updateCurvatureComb();
  updateOverlay();
}

void Sketch3dController::updateCurvatureComb() {
  if (!m_showComb || !isActive()) {
    m_comb = CurvatureCombDrawing();
    m_combLogged.clear();
    m_combScale = 0.0;
    return;
  }
  // The selected curves and the one dragged; with none selected, the
  // splines and ellipses, where a comb tells most (as the 2D sketch's).
  QStringList chosen = editSelection().curves;
  const bool dragging = m_drag.active;
  if (!chosen.isEmpty() && dragging && m_drag.kind != Drag::Kind::Point && !chosen.contains(m_drag.entity)) {
    chosen << m_drag.entity;
  }
  static const QStringList freeForm{QStringLiteral("spline"), QStringLiteral("fitted_spline"),
                                    QStringLiteral("ellipse"), QStringLiteral("elliptical_arc")};
  // While a drag previews, its curves where it would leave them; else the
  // model's solved curves, in the sketch's own frame.
  const bool live = dragging && !m_drag.refused && !m_drag.preview.isEmpty();
  const QJsonObject points = live ? m_drag.preview.value(QStringLiteral("points")).toObject() : QJsonObject();
  const QJsonObject curves = live ? m_drag.preview.value(QStringLiteral("curves")).toObject() : QJsonObject();
  const auto pointAt = [this, &points](const QString& id) -> std::optional<Xyz> {
    if (const std::optional<Xyz> moved = pointValue(points.value(id))) {
      return moved;
    }
    const Sketch3dPoint* p = m_model.point(id);
    return p != nullptr ? std::optional<Xyz>(p->at) : std::nullopt;
  };
  QJsonArray items;
  QStringList combed;
  for (const Sketch3dCurve& curve : m_model.curves) {
    const bool wanted = chosen.isEmpty() ? freeForm.contains(curve.type) : chosen.contains(curve.id);
    if (!wanted) {
      continue;
    }
    QJsonObject item;
    if (live) {
      const QJsonObject geometry = curves.contains(curve.id) ? curves.value(curve.id).toObject()
                                                             : curve.json.value(QStringLiteral("geometry")).toObject();
      const QJsonObject shape = combGeometry(curve, geometry, pointAt);
      if (!shape.isEmpty()) {
        item = QJsonObject{{QStringLiteral("geometry3"), shape}};
      }
    }
    if (item.isEmpty()) {
      item = QJsonObject{{QStringLiteral("sketch"), m_uid}, {QStringLiteral("curve"), curve.id}};
    }
    items.append(item);
    combed << curve.id;
  }
  CurvatureCombDrawing comb;
  if (!items.isEmpty()) {
    // A drag keeps the scale it started with, so that the teeth grow and
    // shrink with the curvature.
    const std::optional<double> scale =
        dragging && m_combScale > 0.0 ? std::optional<double>(m_combScale) : std::nullopt;
    try {
      comb = curvatureCombDrawing(
          queryModel(curvatureCombQuery(items, CurvatureCombSettings::load(), scale, true)));
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("3D sketch curvature comb: %1").arg(QString::fromUtf8(e.what()));
    }
  }
  if (!dragging) {
    m_combScale = comb.scale;
  }
  m_comb = comb;
  const QString log = QStringLiteral("3D sketch curvature comb%1: %2: %3")
                          .arg(dragging ? QStringLiteral(" (dragging)") : QString(),
                               combed.isEmpty() ? QStringLiteral("no curve") : combed.join(QLatin1Char(' ')),
                               curvatureCombLog(comb));
  if (log != m_combLogged) {
    m_combLogged = log;
    qDebug().noquote() << log;
  }
}

} // namespace mitcad::sketch
