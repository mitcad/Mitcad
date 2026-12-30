// SPDX-License-Identifier: MIT
#pragma once

// The threads of a library component that stay cosmetic though Modeled
// Threads is on (mitcad#7715): the model's answers tell how many
// (`cosmetic_threads`) and what a person reads (`cosmetic_threads_message`;
// reference/linked-designs.md, "Modeled Threads of a library component").
// Place Component, Edit Options, Replace Component and Insert from Library
// show these words beside the choice and once it is done.

#include <initializer_list>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "../framework/ModelMessages.hpp"

namespace mitcad {

// The words of an answer, in the interface's language; empty when no thread
// stays cosmetic.
inline QString keptThreadsText(const QJsonObject& answer) {
  const QString text = answer.value(QStringLiteral("cosmetic_threads_message")).toString();
  return text.isEmpty() ? QString() : modelMessage(text);
}

// `done` ("Placed M5x16 on Plate:1.") with those words after it.
inline QString withKeptThreads(const QString& done, const QString& kept) {
  return kept.isEmpty() ? done : done + QLatin1Char(' ') + kept;
}

// An answer without the same words among its warnings, where they stand
// beside the check box already: a problem is shown once.
inline QJsonObject withoutKeptThreads(QJsonObject answer) {
  const QString text = answer.value(QStringLiteral("cosmetic_threads_message")).toString();
  if (text.isEmpty()) {
    return answer;
  }
  for (const char* key : {"warnings", "warning_messages"}) {
    const QString name = QString::fromLatin1(key);
    if (!answer.contains(name)) {
      continue;
    }
    QJsonArray others;
    for (const QJsonValue& warning : answer.value(name).toArray()) {
      if (!warning.toString().endsWith(text)) {
        others.append(warning);
      }
    }
    answer.insert(name, others);
  }
  return answer;
}

} // namespace mitcad
