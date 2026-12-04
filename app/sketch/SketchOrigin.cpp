// SPDX-License-Identifier: MIT
// A sketch's origin chosen on its plane (mitcad#3204); see SketchOrigin.hpp.
#include "SketchOrigin.hpp"

#include <QJsonObject>

namespace mitcad::sketch {

namespace {

const QString kVertex = QStringLiteral("vertex");
const QString kEdge = QStringLiteral("edge");
const QString kBody = QStringLiteral("body");
const QString kPoint = QStringLiteral("point");

} // namespace

QString faceCenterOrigin() {
  return QStringLiteral("face_center");
}

bool isFaceCenterOrigin(const QJsonValue& origin) {
  return origin.isString() && origin.toString() == faceCenterOrigin();
}

bool isOriginPick(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Vertex:
    return !item.owner.isEmpty() && !item.name.isEmpty();
  case SelectKind::Edge:
    return !item.owner.isEmpty() && !item.name.isEmpty() &&
           (item.geometry == QStringLiteral("circle") || item.geometry == QStringLiteral("arc") ||
            item.geometry == QStringLiteral("line"));
  case SelectKind::Point:
    // A construction point's feature uid ("F7"), not the origin point.
    return item.owner.startsWith(QLatin1Char('F'));
  default:
    return false;
  }
}

QJsonValue originRef(const SelectionItem& item) {
  // An edge read back from a definition (originItem) has no curve type:
  // the model tells whether it has a center.
  const bool named = !item.owner.isEmpty() && !item.name.isEmpty();
  switch (item.kind) {
  case SelectKind::Vertex:
    return named ? QJsonValue(QJsonObject{{kVertex, item.name}, {kBody, item.owner}}) : QJsonValue();
  case SelectKind::Edge:
    return named ? QJsonValue(QJsonObject{{kEdge, item.name}, {kBody, item.owner}}) : QJsonValue();
  case SelectKind::Point:
    return isOriginPick(item) ? QJsonValue(QJsonObject{{kPoint, item.owner}}) : QJsonValue();
  default:
    return QJsonValue();
  }
}

std::optional<SelectionItem> originItem(const QJsonValue& origin, const QString& occurrence) {
  const QJsonObject object = origin.toObject();
  SelectionItem item;
  item.occurrence = occurrence;
  if (object.contains(kVertex)) {
    item.kind = SelectKind::Vertex;
    item.name = object.value(kVertex).toString();
    item.owner = object.value(kBody).toString();
  } else if (object.contains(kEdge)) {
    item.kind = SelectKind::Edge;
    item.name = object.value(kEdge).toString();
    item.owner = object.value(kBody).toString();
  } else if (object.contains(kPoint)) {
    item.kind = SelectKind::Point;
    item.owner = object.value(kPoint).toString();
  } else {
    return std::nullopt;
  }
  if (item.owner.isEmpty() || (item.kind != SelectKind::Point && item.name.isEmpty())) {
    return std::nullopt;
  }
  return item;
}

std::optional<std::pair<int, int>> supportAndOrigin(const Selection& selection,
                                                    const std::function<bool(const SelectionItem&)>& isSupport) {
  if (selection.size() != 2) {
    return std::nullopt;
  }
  for (int support = 0; support < 2; ++support) {
    const int point = 1 - support;
    const SelectionItem& plane = selection.at(support);
    const SelectionItem& origin = selection.at(point);
    if (isSupport(plane) && isOriginPick(origin) && origin.occurrence == plane.occurrence) {
      return std::make_pair(support, point);
    }
  }
  return std::nullopt;
}

} // namespace mitcad::sketch
