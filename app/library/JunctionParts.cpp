// SPDX-License-Identifier: MIT
#include "JunctionParts.hpp"

#include <QJsonArray>
#include <QJsonValue>
#include <QObject>

#include "../cloud/CloudLibraryData.hpp"
#include "../framework/ModelMessages.hpp"

namespace mitcad {
namespace {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

} // namespace

QJsonObject fittingAnswer(QJsonObject answer) {
  for (const QString& key : {QStringLiteral("refused"), QStringLiteral("refused_connections")}) {
    QJsonArray waiting;
    for (const QJsonValue& value : answer.value(key).toArray()) {
      if (value.toObject().value(QStringLiteral("needs_mitcad")).isObject()) {
        waiting.append(value);
      }
    }
    answer.insert(key, waiting);
  }
  return answer;
}

QStringList libraryProblems(const QJsonObject& answer) {
  QStringList problems;
  if (answer.contains(QStringLiteral("error"))) {
    problems << modelMessage(text(answer.value(QStringLiteral("error")).toObject(), "message"));
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("unread")).toArray()) {
    const QJsonObject clone = value.toObject();
    const QString needs = cloudlibrary::needsMitcadOf(clone);
    const QString name = text(clone, "url").isEmpty() ? text(clone, "dir") : text(clone, "url");
    //: %1 a library's address, %2 why.
    problems << (needs.isEmpty() ? QObject::tr("The library %1 cannot be read: %2")
                                       .arg(name, modelMessage(text(clone, "reason")))
                                 : needs);
  }
  return problems;
}

QStringList junctionNotes(const QJsonObject& answer) {
  QStringList notes = libraryProblems(answer);
  const QJsonObject fitting = fittingAnswer(answer);
  for (const QString& list : {QStringLiteral("refused_connections"), QStringLiteral("refused")}) {
    for (const QJsonValue& value : fitting.value(list).toArray()) {
      const QJsonObject entry = value.toObject();
      const QString name = text(entry, "name").isEmpty() ? text(entry, "id") : text(entry, "name");
      notes << QStringLiteral("%1: %2").arg(name, cloudlibrary::needsMitcadOf(entry));
    }
  }
  return notes;
}

JunctionSays junctionSays(QStringList notes, bool offered, bool otherMessage, const QString& nothing) {
  if (!offered && notes.isEmpty()) {
    notes << nothing;
  }
  JunctionSays says;
  if (!offered && !otherMessage) {
    says.error = notes.takeFirst();
  }
  says.quiet = notes;
  return says;
}

} // namespace mitcad
