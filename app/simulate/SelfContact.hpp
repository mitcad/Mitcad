// SPDX-License-Identifier: MIT
// A contact of a nonlinear study in which a body touches itself (mitcad#8099;
// core/model/src/simulation/contacts.rs, StudyContact::touches_itself): the
// Contact panel and the Browser's row tell it by this.
#pragma once

#include <algorithm>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace mitcad::simulate {

// Whether the contact names a whole body, or the same faces on both sides.
inline bool touchesItself(const QJsonObject& contact) {
  if (!contact.value(QStringLiteral("itself")).toString().isEmpty()) {
    return true;
  }
  const QJsonArray sides = contact.value(QStringLiteral("sides")).toArray();
  const QJsonArray first = sides.at(0).toArray();
  const QJsonArray second = sides.at(1).toArray();
  const auto allIn = [](const QJsonArray& faces, const QJsonArray& others) {
    return std::all_of(faces.begin(), faces.end(), [&others](const QJsonValue& face) { return others.contains(face); });
  };
  return !first.isEmpty() && allIn(first, second) && allIn(second, first);
}

} // namespace mitcad::simulate
