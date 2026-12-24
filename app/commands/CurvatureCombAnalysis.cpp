// SPDX-License-Identifier: MIT
#include "CurvatureCombAnalysis.hpp"

#include <cmath>

#include <QJsonValue>
#include <QObject>

#include "../framework/LengthUnits.hpp"
#include "../framework/UserText.hpp"

namespace mitcad {
namespace {

// A number with `decimals` decimals, never "-0.00".
QString fixed(double value, int decimals) {
  QString text = QString::number(value, 'f', decimals);
  if (text.startsWith(QLatin1Char('-')) && text.toDouble() == 0.0) {
    text.remove(0, 1);
  }
  return text;
}

// A curve of two or more points, each in `color`, for the overlay's curves.
void addLine(PrintOverlay& overlay, const std::vector<CombPoint>& points, const QColor& color) {
  if (points.size() < 2) {
    return;
  }
  std::vector<float> line;
  std::vector<QRgb> colors;
  line.reserve(points.size() * 3);
  for (const CombPoint& p : points) {
    for (const double coordinate : p) {
      line.push_back(static_cast<float>(coordinate));
    }
    colors.push_back(color.rgb());
  }
  overlay.isoLines.push_back(std::move(line));
  overlay.isoColors.push_back(std::move(colors));
}

} // namespace

QJsonObject curvatureCombAnalysisDef(const QJsonArray& curves, const CurvatureCombSettings& settings, double limit) {
  QJsonObject def{{QStringLiteral("type"), QStringLiteral("curvature_comb")},
                  {QStringLiteral("curves"), curves},
                  {QStringLiteral("teeth"), settings.teeth},
                  {QStringLiteral("size"), settings.size}};
  if (std::isfinite(limit) && limit > 0.0) {
    def.insert(QStringLiteral("limit"), limit);
  }
  return def;
}

CurvatureCombSettings curvatureCombSettingsOf(const QJsonObject& def) {
  CurvatureCombSettings settings;
  settings.teeth = def.value(QStringLiteral("teeth")).toInt(CurvatureCombSettings::kDefaultTeeth);
  settings.size = def.value(QStringLiteral("size")).toDouble(1.0);
  if (!settings.valid()) {
    settings = CurvatureCombSettings();
  }
  return settings;
}

double curvatureCombLimitOf(const QJsonObject& def) {
  const double limit = def.value(QStringLiteral("limit")).toDouble();
  return std::isfinite(limit) && limit > 0.0 ? limit : 0.0;
}

QJsonObject curvatureCombAnalysisQuery(const QJsonObject& def) {
  const double limit = curvatureCombLimitOf(def);
  return curvatureCombQuery(def.value(QStringLiteral("curves")).toArray(), curvatureCombSettingsOf(def), std::nullopt,
                            false, limit > 0.0 ? std::optional<double>(limit) : std::nullopt);
}

QString runCurvatureCombAnalysis(const QJsonObject& def, const PrintQuery& query, QJsonObject& answer) {
  answer = query(curvatureCombAnalysisQuery(def), false);
  const QJsonValue error = answer.value(QStringLiteral("error"));
  if (error.isString()) {
    return userText(error.toString());
  }
  const CurvatureCombDrawing drawing = curvatureCombDrawing(answer);
  if (drawing.answered == 0) {
    // In plain words (mitcad#1612).
    return drawing.errors.isEmpty() ? QObject::tr("No curve to comb.") : userText(drawing.errors.first());
  }
  return QString();
}

QJsonObject curvatureCombOverlayJson(const QJsonObject& answer, const QString& title) {
  return {{QStringLiteral("curvature_comb"), answer}, {QStringLiteral("title"), title}};
}

QString curvatureCombRadiusLabel(double radius, const QString& unit) {
  return QObject::tr("Radius %1").arg(readoutLength(radius, unit, QStringLiteral("%1 mm").arg(fixed(radius, 2))));
}

void addCurvatureCombOverlay(const QJsonObject& json, const CurvatureCombColors& colors, PrintOverlay& overlay) {
  const QJsonObject answer = json.value(QStringLiteral("curvature_comb")).toObject();
  if (answer.isEmpty()) {
    return;
  }
  const QString unit = json.value(QStringLiteral("unit")).toString();
  overlay.unit = unit;
  overlay.title = json.value(QStringLiteral("title")).toString();
  // The legend keeps the colors its curves were drawn with.
  overlay.surface = true;
  const CurvatureCombDrawing drawing = curvatureCombDrawing(answer);
  // The teeth, each in the comb's color or, under the limit, in the
  // under-limit one; the envelope through their tips.
  for (const CurvatureCombDrawing::Curve& curve : drawing.curves) {
    for (std::size_t i = 0; i < curve.points.size() && i < curve.tips.size(); ++i) {
      if (curve.points[i] == curve.tips[i]) {
        continue;
      }
      const bool under = i < curve.under.size() && curve.under[i];
      addLine(overlay, {curve.points[i], curve.tips[i]}, under ? colors.under : colors.comb);
    }
    std::vector<CombPoint> envelope = curve.tips;
    if (curve.closed && envelope.size() > 2) {
      envelope.push_back(envelope.front());
    }
    addLine(overlay, envelope, colors.comb);
  }
  // The portions under the limit, short ones without a tooth too.
  for (const CurvatureCombDrawing::Portion& portion : drawing.portions) {
    addLine(overlay, portion.points, colors.under);
  }
  // Each curve's tightest bend with its radius; the inflections as rings.
  for (const CurvatureCombDrawing::Marker& marker : drawing.markers) {
    overlay.markers.push_back({marker.point, curvatureCombRadiusLabel(marker.radius, unit), colors.comb});
  }
  for (const CombPoint& p : drawing.inflections) {
    overlay.markers.push_back({p, QString(), colors.comb});
  }
  overlay.legend.emplace_back(colors.comb, QObject::tr("Curvature comb"));
  if (drawing.limit > 0.0) {
    overlay.legend.emplace_back(
        colors.under, QObject::tr("Radius under %1")
                          .arg(readoutLength(drawing.limit, unit, QStringLiteral("%1 mm").arg(fixed(drawing.limit, 2)))));
  }
}

namespace {

bool isCombOf(const QJsonObject& analysis) {
  return analysis.value(QStringLiteral("type")).toString() == QStringLiteral("curvature_comb");
}

// A curve of the open sketch: `{"sketch": <it>, "curve"}`, whatever its
// occurrence.
bool sketchCurve(const QJsonValue& value, const QString& sketch) {
  const QJsonObject curve = value.toObject();
  return curve.value(QStringLiteral("sketch")).toString() == sketch && curve.value(QStringLiteral("curve")).isString();
}

} // namespace

SketchCurvatureComb sketchCurvatureCombOf(const QJsonObject& analysis, const QString& sketch) {
  SketchCurvatureComb comb;
  if (sketch.isEmpty() || !isCombOf(analysis)) {
    return comb;
  }
  for (const QJsonValue& value : analysis.value(QStringLiteral("curves")).toArray()) {
    const QString curve = value.toObject().value(QStringLiteral("curve")).toString();
    if (sketchCurve(value, sketch) && !comb.curves.contains(curve)) {
      comb.curves << curve;
    }
  }
  if (comb.curves.isEmpty()) {
    return comb;
  }
  comb.name = analysis.value(QStringLiteral("name")).toString();
  comb.sketch = sketch;
  comb.settings = curvatureCombSettingsOf(analysis);
  comb.limit = curvatureCombLimitOf(analysis);
  return comb;
}

QJsonObject curvatureCombWithoutSketch(const QJsonObject& analysis, const QString& sketch) {
  if (sketch.isEmpty() || !isCombOf(analysis)) {
    return analysis;
  }
  QJsonArray others;
  for (const QJsonValue& value : analysis.value(QStringLiteral("curves")).toArray()) {
    if (!sketchCurve(value, sketch)) {
      others.append(value);
    }
  }
  QJsonObject rest = analysis;
  rest.insert(QStringLiteral("curves"), others);
  return rest;
}

} // namespace mitcad
