// SPDX-License-Identifier: MIT
#include "PatternPlaces.hpp"

#include <QJsonArray>
#include <QJsonValue>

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

} // namespace mitcad::cmd
