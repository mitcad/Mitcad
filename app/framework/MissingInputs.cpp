// SPDX-License-Identifier: MIT
#include "MissingInputs.hpp"

#include <QJsonArray>
#include <QString>

namespace mitcad {

namespace {

bool namesMissing(const QJsonValue& value) {
  const QString missing = QStringLiteral("F18446744073709551614");
  const QJsonObject object = value.toObject();
  return object.value(QStringLiteral("sketch")).toString() == missing ||
         object.value(QStringLiteral("feature")).toString() == missing;
}

// The list without its marked items; a profile of curves (`entries`)
// without its marked curves.
QJsonArray withoutMissing(const QJsonArray& items, int& leftOut) {
  const QString entries = QStringLiteral("entries");
  QJsonArray kept;
  for (const QJsonValue& item : items) {
    if (namesMissing(item)) {
      ++leftOut;
      continue;
    }
    QJsonObject object = item.toObject();
    const QJsonArray curves = object.value(entries).toArray();
    if (!curves.isEmpty()) {
      const QJsonArray left = withoutMissing(curves, leftOut);
      if (left.isEmpty()) {
        continue;
      }
      object.insert(entries, left);
      kept.append(object);
      continue;
    }
    kept.append(item);
  }
  return kept;
}

} // namespace

QJsonObject withoutMissingInputs(const QJsonObject& def, int& leftOut) {
  leftOut = 0;
  QJsonObject kept = def;
  for (const QString& key : {QStringLiteral("profiles"), QStringLiteral("profile_curves"), QStringLiteral("sections"),
                             QStringLiteral("keepouts")}) {
    const QJsonArray items = kept.value(key).toArray();
    const int before = leftOut;
    const QJsonArray left = withoutMissing(items, leftOut);
    if (leftOut == before) {
      continue;
    }
    if (left.isEmpty() && key == QStringLiteral("profile_curves")) {
      kept.remove(key);
    } else {
      kept.insert(key, left);
    }
  }
  const QString curves = QStringLiteral("curves");
  if (namesMissing(kept.value(curves))) {
    ++leftOut;
    kept.remove(curves);
  }
  // The profile that bounds a pattern's copies (mitcad#7250).
  const QString boundary = QStringLiteral("boundary");
  if (namesMissing(kept.value(boundary).toObject().value(QStringLiteral("profile")))) {
    ++leftOut;
    kept.remove(boundary);
  }
  // A sheet perforation's outline.
  const QString outline = QStringLiteral("outline");
  QJsonObject around = kept.value(outline).toObject();
  const QString profiles = QStringLiteral("profiles");
  const int before = leftOut;
  const QJsonArray left = withoutMissing(around.value(profiles).toArray(), leftOut);
  if (leftOut != before) {
    around.insert(profiles, left);
    kept.insert(outline, around);
  }
  return kept;
}

} // namespace mitcad
