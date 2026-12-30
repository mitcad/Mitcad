// SPDX-License-Identifier: MIT
#include "PartSearch.hpp"

#include <QJsonArray>
#include <QJsonValue>

namespace mitcad {

QJsonObject searchQuestion(const char* name, const QString& text, const QString& language) {
  return {{QStringLiteral("cmd"), QLatin1String(name)},
          {QStringLiteral("text"), text},
          {QStringLiteral("language"), language}};
}

CloudSearches cloudSearches(const QJsonObject& answer) {
  const QJsonObject corrected = answer.value(QStringLiteral("corrected")).toObject();
  CloudSearches searches;
  searches.text = (corrected.isEmpty() ? answer : corrected).value(QStringLiteral("cloud_text")).toString();
  // None in English, where the words are English already.
  for (const QJsonValue& value : answer.value(QStringLiteral("cloud_texts")).toArray()) {
    const QString one = value.toString();
    if (!one.isEmpty() && one != searches.text) {
      searches.english << one;
    }
  }
  return searches;
}

} // namespace mitcad
