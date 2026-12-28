// SPDX-License-Identifier: MIT
#include "StudyNames.hpp"

#include <algorithm>

#include <QJsonObject>
#include <QJsonValue>
#include <QLatin1Char>
#include <QStringList>

namespace mitcad::simulate {

QString studyNameStem(const QString& kind) {
  // The kinds the app calls by another name than the files do (mitcad#7166,
  // "airflow" since mitcad#7164).
  if (kind == QLatin1String("aerodynamics")) {
    return QStringLiteral("Aircraft");
  }
  if (kind == QLatin1String("airflow")) {
    return QStringLiteral("ExternalFlow");
  }
  if (kind == QLatin1String("drop")) {
    return QStringLiteral("DropTest");
  }
  QString stem;
  const QStringList words = kind.split(QLatin1Char('_'), Qt::SkipEmptyParts);
  for (const QString& word : words) {
    stem += word.left(1).toUpper() + word.mid(1);
  }
  return stem;
}

QString nextStudyName(const QString& kind, const QJsonArray& studies) {
  const QString stem = studyNameStem(kind);
  for (int n = 1;; ++n) {
    const QString name = stem + QString::number(n);
    const bool taken = std::any_of(studies.begin(), studies.end(), [&name](const QJsonValue& study) {
      return study.toObject().value(QStringLiteral("name")).toString() == name;
    });
    if (!taken) {
      return name;
    }
  }
}

} // namespace mitcad::simulate
