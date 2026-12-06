// SPDX-License-Identifier: MIT
#include "CurvatureComb.hpp"

#include <cmath>

#include <QJsonValue>
#include <QList>
#include <QLocale>
#include <QSettings>

namespace mitcad {

namespace {

const QString kTeethKey = QStringLiteral("curvatureComb/teeth");
const QString kSizeKey = QStringLiteral("curvatureComb/size");

CombPoint pointOf(const QJsonValue& value) {
  const QJsonArray xyz = value.toArray();
  return {xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble()};
}

// A number to 0.1, without a trailing ".0" and never "-0".
QString number(double value) {
  const double rounded = std::round(value * 10.0) / 10.0 + 0.0;
  return QString::number(rounded, 'g', 12);
}

QString pointText(const CombPoint& p) {
  return QStringLiteral("(%1, %2, %3)").arg(number(p[0]), number(p[1]), number(p[2]));
}

} // namespace

CurvatureCombSettings CurvatureCombSettings::load() {
  QSettings settings;
  CurvatureCombSettings kept;
  kept.teeth = settings.value(kTeethKey, kDefaultTeeth).toInt();
  kept.size = settings.value(kSizeKey, 1.0).toDouble();
  if (!kept.valid()) {
    kept = CurvatureCombSettings();
  }
  return kept;
}

void CurvatureCombSettings::save() const {
  if (!valid()) {
    return;
  }
  QSettings settings;
  settings.setValue(kTeethKey, teeth);
  settings.setValue(kSizeKey, size);
}

bool CurvatureCombSettings::valid() const {
  return teeth >= kMinTeeth && teeth <= kMaxTeeth && std::isfinite(size) && size > 0.0;
}

QJsonObject curvatureCombQuery(const QJsonArray& items, const CurvatureCombSettings& settings,
                               std::optional<double> scale, bool inSketch, std::optional<double> limit,
                               const std::optional<CombRead>& read) {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("curvature_comb")},
                    {QStringLiteral("items"), items},
                    {QStringLiteral("teeth"), settings.teeth},
                    {QStringLiteral("size"), settings.size}};
  if (scale && *scale > 0.0) {
    query.insert(QStringLiteral("scale"), *scale);
  }
  if (inSketch) {
    query.insert(QStringLiteral("in_sketch"), true);
  }
  if (limit && std::isfinite(*limit) && *limit > 0.0) {
    query.insert(QStringLiteral("limit"), *limit);
  }
  if (read && read->item >= 0 && read->item < items.size()) {
    query.insert(QStringLiteral("read"),
                 QJsonObject{{QStringLiteral("item"), read->item},
                             {QStringLiteral("at"), QJsonArray{read->at[0], read->at[1], read->at[2]}}});
  }
  return query;
}

std::vector<std::pair<CombPoint, CombPoint>> CurvatureCombDrawing::teethLines() const {
  std::vector<std::pair<CombPoint, CombPoint>> lines;
  for (const Curve& curve : curves) {
    for (std::size_t i = 0; i < curve.points.size() && i < curve.tips.size(); ++i) {
      if (curve.points[i] != curve.tips[i]) {
        lines.emplace_back(curve.points[i], curve.tips[i]);
      }
    }
  }
  return lines;
}

std::vector<std::pair<CombPoint, CombPoint>> CurvatureCombDrawing::underTeethLines() const {
  std::vector<std::pair<CombPoint, CombPoint>> lines;
  for (const Curve& curve : curves) {
    for (std::size_t i = 0; i < curve.points.size() && i < curve.tips.size() && i < curve.under.size(); ++i) {
      if (curve.under[i] && curve.points[i] != curve.tips[i]) {
        lines.emplace_back(curve.points[i], curve.tips[i]);
      }
    }
  }
  return lines;
}

std::vector<std::pair<CombPoint, CombPoint>> CurvatureCombDrawing::portionLines() const {
  std::vector<std::pair<CombPoint, CombPoint>> lines;
  for (const Portion& portion : portions) {
    for (std::size_t i = 0; i + 1 < portion.points.size(); ++i) {
      lines.emplace_back(portion.points[i], portion.points[i + 1]);
    }
  }
  return lines;
}

std::vector<CombPoint> CurvatureCombDrawing::smallestPoints() const {
  std::vector<CombPoint> points;
  for (const Marker& marker : markers) {
    if (marker.smallest) {
      points.push_back(marker.point);
    }
  }
  return points;
}

bool curvatureCombSettingsFrom(const QString& density, const QString& scale, CurvatureCombSettings& settings) {
  bool numberOk = false;
  bool sizeOk = false;
  const int teeth = density.trimmed().toInt(&numberOk);
  const double size = QLocale::c().toDouble(scale.trimmed(), &sizeOk);
  CurvatureCombSettings made;
  made.teeth = teeth;
  made.size = size;
  if (!numberOk || !sizeOk || !made.valid()) {
    return false;
  }
  settings = made;
  return true;
}

std::vector<std::pair<CombPoint, CombPoint>> CurvatureCombDrawing::envelopeLines() const {
  std::vector<std::pair<CombPoint, CombPoint>> lines;
  for (const Curve& curve : curves) {
    const std::size_t count = curve.tips.size();
    for (std::size_t i = 0; i + 1 < count; ++i) {
      lines.emplace_back(curve.tips[i], curve.tips[i + 1]);
    }
    if (curve.closed && count > 2) {
      lines.emplace_back(curve.tips[count - 1], curve.tips[0]);
    }
  }
  return lines;
}

CurvatureCombDrawing curvatureCombDrawing(const QJsonObject& answer) {
  CurvatureCombDrawing drawing;
  drawing.scale = answer.value(QStringLiteral("scale")).toDouble();
  drawing.teeth = answer.value(QStringLiteral("teeth")).toInt();
  drawing.limit = answer.value(QStringLiteral("limit")).toDouble();
  // The combs that have the smallest radius (mitcad#3636), by their index.
  const QJsonObject smallest = answer.value(QStringLiteral("smallest")).toObject();
  QList<int> smallestCombs;
  for (const QJsonValue& index : smallest.value(QStringLiteral("combs")).toArray()) {
    smallestCombs << index.toInt(-1);
  }
  const QJsonArray combs = answer.value(QStringLiteral("combs")).toArray();
  for (int index = 0; index < combs.size(); ++index) {
    const QJsonObject comb = combs.at(index).toObject();
    const int item = comb.value(QStringLiteral("item")).toInt(-1);
    if (comb.contains(QStringLiteral("error"))) {
      drawing.errors << comb.value(QStringLiteral("error")).toString();
      continue;
    }
    ++drawing.answered;
    for (const QJsonValue& inflection : comb.value(QStringLiteral("inflections")).toArray()) {
      drawing.inflections.push_back(pointOf(inflection.toObject().value(QStringLiteral("point"))));
    }
    const double radius = comb.value(QStringLiteral("min_radius")).toDouble();
    if (radius > 0.0 && (drawing.minRadius <= 0.0 || radius < drawing.minRadius)) {
      drawing.minRadius = radius;
    }
    // Its tightest bend's marker and the portions under the limit
    // (mitcad#3636).
    const QJsonObject tightest = comb.value(QStringLiteral("tightest")).toObject();
    if (tightest.value(QStringLiteral("radius")).toDouble() > 0.0) {
      CurvatureCombDrawing::Marker marker;
      marker.item = item;
      marker.point = pointOf(tightest.value(QStringLiteral("point")));
      marker.radius = tightest.value(QStringLiteral("radius")).toDouble();
      marker.smallest = smallestCombs.contains(index);
      drawing.markers.push_back(marker);
    }
    for (const QJsonValue& value : comb.value(QStringLiteral("under")).toArray()) {
      CurvatureCombDrawing::Portion portion;
      portion.item = item;
      for (const QJsonValue& point : value.toObject().value(QStringLiteral("points")).toArray()) {
        portion.points.push_back(pointOf(point));
      }
      if (portion.points.size() >= 2) {
        drawing.portions.push_back(std::move(portion));
      }
    }
    const QJsonArray teeth = comb.value(QStringLiteral("teeth")).toArray();
    if (comb.value(QStringLiteral("straight")).toBool() || teeth.isEmpty()) {
      ++drawing.straight;
      continue;
    }
    CurvatureCombDrawing::Curve curve;
    curve.item = item;
    curve.closed = comb.value(QStringLiteral("closed")).toBool();
    for (const QJsonValue& toothValue : teeth) {
      const QJsonObject tooth = toothValue.toObject();
      curve.points.push_back(pointOf(tooth.value(QStringLiteral("point"))));
      curve.tips.push_back(pointOf(tooth.value(QStringLiteral("tip"))));
      curve.under.push_back(tooth.value(QStringLiteral("under")).toBool());
    }
    drawing.curves.push_back(std::move(curve));
  }
  // The model's smallest radius, refined on the curves (mitcad#3636).
  if (smallest.value(QStringLiteral("radius")).toDouble() > 0.0) {
    drawing.minRadius = smallest.value(QStringLiteral("radius")).toDouble();
  }
  // Read Radius' place (mitcad#3636).
  const QJsonObject reading = answer.value(QStringLiteral("reading")).toObject();
  if (!reading.isEmpty()) {
    CurvatureCombDrawing::Reading& read = drawing.reading;
    read.error = reading.value(QStringLiteral("error")).toString();
    read.point = pointOf(reading.value(QStringLiteral("point")));
    const QString state = reading.value(QStringLiteral("state")).toString();
    if (state == QStringLiteral("bent")) {
      read.state = CurvatureCombDrawing::Reading::State::Bent;
      read.radius = reading.value(QStringLiteral("radius")).toDouble();
      read.center = pointOf(reading.value(QStringLiteral("center")));
      read.axis = pointOf(reading.value(QStringLiteral("axis")));
    } else if (state == QStringLiteral("straight")) {
      read.state = CurvatureCombDrawing::Reading::State::Straight;
    } else if (state == QStringLiteral("undefined")) {
      read.state = CurvatureCombDrawing::Reading::State::Undefined;
    }
  }
  return drawing;
}

QString curvatureCombLog(const CurvatureCombDrawing& drawing) {
  QStringList parts;
  if (drawing.answered == 0) {
    parts << QStringLiteral("no curve");
  } else {
    QString curves = QStringLiteral("%1 curve(s)").arg(drawing.answered);
    if (drawing.straight > 0) {
      curves += QStringLiteral(" (%1 straight)").arg(drawing.straight);
    }
    parts << curves << QStringLiteral("%1 teeth each").arg(drawing.teeth);
    QStringList at;
    for (const CombPoint& p : drawing.inflections) {
      at << pointText(p);
    }
    parts << (at.isEmpty() ? QStringLiteral("no inflection")
                           : QStringLiteral("%1 inflection(s) at %2").arg(at.size()).arg(at.join(QStringLiteral(", "))));
    if (drawing.minRadius > 0.0) {
      parts << QStringLiteral("minimum radius %1 mm").arg(number(drawing.minRadius));
    }
    parts << QStringLiteral("scale %1").arg(number(drawing.scale));
    // Each curve's tightest bend, the smallest starred (mitcad#3636).
    if (!drawing.markers.empty()) {
      QStringList tightest;
      for (const CurvatureCombDrawing::Marker& marker : drawing.markers) {
        tightest << QStringLiteral("%1 mm at %2%3")
                        .arg(number(marker.radius), pointText(marker.point),
                             marker.smallest ? QStringLiteral("*") : QString());
      }
      parts << QStringLiteral("tightest %1").arg(tightest.join(QStringLiteral(", ")));
    }
    if (drawing.limit > 0.0) {
      parts << QStringLiteral("%1 portion(s) under %2 mm").arg(drawing.portions.size()).arg(number(drawing.limit));
    }
  }
  // Read Radius (mitcad#3636).
  using State = CurvatureCombDrawing::Reading::State;
  const CurvatureCombDrawing::Reading& read = drawing.reading;
  if (read.state == State::Bent) {
    parts << QStringLiteral("read %1 mm at %2").arg(number(read.radius), pointText(read.point));
  } else if (read.state == State::Straight) {
    parts << QStringLiteral("read infinite radius at %1").arg(pointText(read.point));
  } else if (read.state == State::Undefined) {
    parts << QStringLiteral("read undefined at %1").arg(pointText(read.point));
  }
  QString log = parts.join(QStringLiteral(", "));
  for (const QString& error : drawing.errors) {
    log += QStringLiteral("; %1").arg(error);
  }
  return log;
}

} // namespace mitcad
