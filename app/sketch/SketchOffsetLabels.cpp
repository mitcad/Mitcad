// SPDX-License-Identifier: MIT
// One sketch dimension label per offset distance (mitcad#3468, GitHub
// mitcad/Mitcad#1179): an exact offset holds its distance with a dimension
// at each pair of curves (core/sketch/src/offset_labels.rs), which the
// `sketch` query marks with the offset and a rank. A view draws the label,
// rank 0, or when that cannot be drawn the next one it can, so that each
// offset distance stays visible, editable and pickable once.
// An offset of an ellipse or a spline has no dimension: its label comes from
// its record (mitcad#7206, GitHub mitcad/Mitcad#2005; addDerivedOffsetLabels).
// Only the sketch model's data: the app's unit tests take this file alone.
#include "SketchModel.hpp"

#include <map>

#include <QJsonArray>
#include <QJsonObject>

namespace mitcad::sketch {

std::vector<bool> SketchModel::drawnDimensions(const std::vector<bool>& drawable) const {
  std::vector<bool> drawn(dimensions.size(), false);
  // Each offset distance's label: its drawable dimension of the lowest rank.
  std::map<QString, std::size_t> labels;
  for (std::size_t i = 0; i < dimensions.size() && i < drawable.size(); ++i) {
    if (!drawable[i]) {
      continue;
    }
    const DimensionData& d = dimensions[i];
    if (d.offsetLabel.isEmpty()) {
      drawn[i] = true;
      continue;
    }
    const auto found = labels.find(d.offsetLabel);
    if (found == labels.end()) {
      labels.emplace(d.offsetLabel, i);
    } else if (d.offsetRank < dimensions[found->second].offsetRank) {
      found->second = i;
    }
  }
  for (const auto& label : labels) {
    drawn[label.second] = true;
  }
  return drawn;
}

void SketchModel::addDerivedOffsetLabels(const QJsonObject& sketch) {
  for (const QJsonValue& value : sketch.value(QStringLiteral("derived_offset_labels")).toArray()) {
    const QJsonObject label = value.toObject();
    DimensionData d;
    d.id = label.value(QStringLiteral("offset")).toString();
    d.type = QStringLiteral("derived_offset");
    d.json = label;
    d.refs = {label.value(QStringLiteral("source")).toString(), label.value(QStringLiteral("copy")).toString()};
    d.parameter = label.value(QStringLiteral("value")).toString();
    d.expression = label.value(QStringLiteral("expression")).toString();
    d.parameterLink = label.value(QStringLiteral("parameter_link")).toBool();
    d.comment = label.value(QStringLiteral("comment")).toString();
    d.limited = label.value(QStringLiteral("limited")).toString();
    d.limitMessage = label.value(QStringLiteral("limit_message")).toString();
    d.measured = label.value(QStringLiteral("measured")).toDouble();
    d.offsetLabel = d.id;
    dimensions.push_back(d);
  }
}

} // namespace mitcad::sketch
