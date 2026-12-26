// SPDX-License-Identifier: MIT
#include "CamTabPositions.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <optional>

#include <QJsonObject>

namespace mitcad::cam {

SelectionItem tabPosition(const SelectionItem& clicked, const Selection& held, double reach) {
  if ((clicked.kind != SelectKind::Edge && clicked.kind != SelectKind::SketchCurve) || !clicked.at) {
    return clicked;
  }
  // The view draws a component's sketch placed already, so a click on its
  // curve is a point of the design; one on a body's edge is in the body's
  // component, placed by the occurrence.
  const QString occurrence = clicked.kind == SelectKind::SketchCurve ? QString() : clicked.occurrence;
  const std::array<double, 3>& at = *clicked.at;
  for (const SelectionItem& item : held) {
    const std::optional<std::array<double, 3>> place = fixedPointOf(item);
    if (place && item.occurrence == occurrence &&
        std::hypot((*place)[0] - at[0], (*place)[1] - at[1], (*place)[2] - at[2]) <= reach) {
      return item;
    }
  }
  return fixedPointItem(at, occurrence);
}

double tabReach(double width) {
  constexpr double kLeast = 0.5;
  return std::isfinite(width) ? std::max(kLeast, width / 2.0) : kLeast;
}

SelectionItem placeItem(const QJsonValue& at, const QString& occurrence) {
  // A sketch's point has its id there.
  const QJsonArray place = at.toObject().value(QStringLiteral("point")).toArray();
  if (place.size() != 3) {
    return SelectionItem();
  }
  return fixedPointItem({place.at(0).toDouble(), place.at(1).toDouble(), place.at(2).toDouble()}, occurrence);
}

Selection tabPositionItems(const QJsonArray& positions,
                           const std::function<Selection(const QJsonArray&)>& itemsOf) {
  Selection items;
  for (const QJsonValue& value : positions) {
    const QJsonObject input = value.toObject();
    const SelectionItem place =
        placeItem(input.value(QStringLiteral("at")), input.value(QStringLiteral("occurrence")).toString());
    if (place.isValid()) {
      items.append(place);
    } else {
      items += itemsOf(QJsonArray{value});
    }
  }
  return items;
}

} // namespace mitcad::cam
