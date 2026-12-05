// SPDX-License-Identifier: MIT
#include "PatternPlaces.hpp"

#include <cmath>

#include <QJsonArray>
#include <QJsonValue>

#include <gp_Vec.hxx>

namespace mitcad::cmd {

std::vector<std::optional<gp_Pnt>> elementPointsOf(const QJsonObject& preview) {
  std::vector<std::optional<gp_Pnt>> points;
  for (const QJsonValue& value : preview.value(QStringLiteral("element_points")).toArray()) {
    const QJsonArray xyz = value.toArray();
    if (xyz.size() == 3) {
      points.emplace_back(gp_Pnt(xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble()));
    } else {
      points.emplace_back(std::nullopt);
    }
  }
  return points;
}

std::optional<gp_Pnt> patternSeedOf(const QJsonObject& preview, const std::optional<gp_Pnt>& picked) {
  const std::vector<std::optional<gp_Pnt>> points = elementPointsOf(preview);
  if (!points.empty() && points.front()) {
    return points.front();
  }
  return picked;
}

namespace {

// A point `[x, y, z]` of finite numbers.
std::optional<gp_Pnt> finitePoint(const QJsonValue& value) {
  const QJsonArray xyz = value.toArray();
  if (xyz.size() != 3) {
    return std::nullopt;
  }
  for (const QJsonValue& v : xyz) {
    if (!v.isDouble() || !std::isfinite(v.toDouble())) {
      return std::nullopt;
    }
  }
  return gp_Pnt(xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble());
}

} // namespace

std::optional<PathRunPlaces> pathRunOf(const QJsonObject& preview) {
  const QJsonObject run = preview.value(QStringLiteral("path_run")).toObject();
  const std::optional<gp_Pnt> start = finitePoint(run.value(QStringLiteral("start")));
  if (!start) {
    return std::nullopt;
  }
  PathRunPlaces places;
  places.start = *start;
  if (const std::optional<gp_Pnt> way = finitePoint(run.value(QStringLiteral("direction")));
      way && gp_Vec(way->XYZ()).Magnitude() > 1e-9) {
    places.direction = gp_Dir(way->XYZ());
  }
  // An end at the start (no copy) is no end.
  const auto apart = [&places](const std::optional<gp_Pnt>& point) -> std::optional<gp_Pnt> {
    if (point && point->Distance(places.start) > 1e-6) {
      return point;
    }
    return std::nullopt;
  };
  places.end = apart(finitePoint(run.value(QStringLiteral("end"))));
  places.back = apart(finitePoint(run.value(QStringLiteral("back"))));
  places.bend = apart(finitePoint(run.value(QStringLiteral("bend")).toObject().value(QStringLiteral("point"))));
  return places;
}

} // namespace mitcad::cmd
