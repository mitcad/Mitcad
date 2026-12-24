// SPDX-License-Identifier: MIT
// The geometry a support's or load's axis follows: see AxisReference.hpp.
#include "AxisReference.hpp"

#include <QJsonArray>
#include <QJsonValue>
#include <QString>

namespace mitcad::simulate {

namespace {

const QString kAxis = QStringLiteral("axis");
const QString kAxisReference = QStringLiteral("axis_reference");
const QString kReference = QStringLiteral("reference");
const QString kOccurrence = QStringLiteral("occurrence");
const QString kFaces = QStringLiteral("faces");

// The name of the face an axis_reference is; undefined for other geometry.
QJsonValue faceOf(const QJsonObject& by) {
  return by.value(kReference).toObject().value(QStringLiteral("face"));
}

bool isFaceOf(const QJsonObject& by, const QJsonObject& item) {
  const QJsonValue face = faceOf(by);
  return face.isString() && item.value(kFaces).toArray().contains(face);
}

} // namespace

QJsonObject axisReference(const SelectionItem& from) {
  QJsonObject by{{kReference, from.reference()}};
  if (!from.occurrence.isEmpty()) {
    by.insert(kOccurrence, from.occurrence);
  }
  return by;
}

void loadAxis(const QJsonObject& item, const SelectionItem& followed, CommandState& state) {
  const QJsonObject by = item.value(kAxisReference).toObject();
  QJsonObject kept;
  if (!by.isEmpty() && followed.isValid() && !isFaceOf(by, item)) {
    SelectionItem picked = followed;
    picked.occurrence = by.value(kOccurrence).toString();
    state.setItems(kAxis, Selection{picked});
  } else {
    for (const QString& key : {kAxis, kAxisReference}) {
      if (item.contains(key)) {
        kept.insert(key, item.value(key));
      }
    }
  }
  state.setObject(QStringLiteral("kept_axis"), kept);
}

bool keptAxisGivesWay(const QJsonObject& kept, const QJsonObject& edited, const QJsonObject& item) {
  const QJsonObject by = kept.value(kAxisReference).toObject();
  if (!by.isEmpty()) {
    return isFaceOf(by, edited) && !isFaceOf(by, item);
  }
  const QString type = item.value(QStringLiteral("type")).toString();
  return (type == QStringLiteral("pin") || type == QStringLiteral("bearing")) &&
         item.value(kFaces) != edited.value(kFaces);
}

} // namespace mitcad::simulate
